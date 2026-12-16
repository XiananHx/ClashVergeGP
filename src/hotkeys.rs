//! Cross-platform global hotkeys via `global-hotkey`.

use std::cell::RefCell;
use std::collections::HashMap;
use std::str::FromStr;
use std::sync::{Arc, Mutex};

use anyhow::{Result, anyhow};
use global_hotkey::hotkey::HotKey;
use global_hotkey::{GlobalHotKeyEvent, GlobalHotKeyManager, HotKeyState};

use crate::core::settings::HotkeyConfig;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HotkeyAction {
    ToggleWindow,
    ToggleSystemProxy,
    ToggleTun,
    CycleMode,
}

pub struct HotkeyHandle {
    manager: GlobalHotKeyManager,
    registered: RefCell<Vec<HotKey>>,
    map: Arc<Mutex<HashMap<u32, HotkeyAction>>>,
}

impl HotkeyHandle {
    pub fn new(
        config: &HotkeyConfig,
    ) -> Result<(Self, async_channel::Receiver<HotkeyAction>)> {
        let manager =
            GlobalHotKeyManager::new().map_err(|e| anyhow!("初始化全局快捷键失败: {e}"))?;
        let map: Arc<Mutex<HashMap<u32, HotkeyAction>>> = Arc::new(Mutex::new(HashMap::new()));
        let (tx, rx) = async_channel::unbounded::<HotkeyAction>();

        let map_cb = map.clone();
        GlobalHotKeyEvent::set_event_handler(Some(move |event: GlobalHotKeyEvent| {
            if event.state() == HotKeyState::Pressed {
                if let Some(&action) = map_cb.lock().unwrap().get(&event.id()) {
                    let _ = tx.try_send(action);
                }
            }
        }));

        let handle = Self {
            manager,
            registered: RefCell::new(Vec::new()),
            map,
        };
        let _ = handle.apply(config);
        Ok((handle, rx))
    }

    /// Unregister previous hotkeys and register all non-empty entries in `config`.
    /// Returns any registration warnings/errors.
    pub fn apply(&self, config: &HotkeyConfig) -> Vec<String> {
        let old: Vec<HotKey> = self.registered.borrow_mut().drain(..).collect();
        if !old.is_empty() {
            let _ = self.manager.unregister_all(&old);
        }
        self.map.lock().unwrap().clear();

        let entries = [
            ("显示/隐藏窗口", &config.toggle_window, HotkeyAction::ToggleWindow),
            ("开关系统代理", &config.toggle_sysproxy, HotkeyAction::ToggleSystemProxy),
            ("开关 TUN 模式", &config.toggle_tun, HotkeyAction::ToggleTun),
            ("切换代理模式", &config.cycle_mode, HotkeyAction::CycleMode),
        ];

        let mut errors = Vec::new();
        for (label, raw, action) in entries {
            let raw = raw.trim();
            if raw.is_empty() {
                continue;
            }
            match HotKey::from_str(raw) {
                Ok(hk) => match self.manager.register(hk) {
                    Ok(()) => {
                        self.map.lock().unwrap().insert(hk.id(), action);
                        self.registered.borrow_mut().push(hk);
                    }
                    Err(err) => {
                        errors.push(format!("{label} ({raw}) 注册失败: {err}"));
                    }
                },
                Err(err) => {
                    errors.push(format!("{label} ({raw}) 格式无效: {err}"));
                }
            }
        }
        errors
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_default_hotkeys() {
        let cfg = HotkeyConfig::default();
        assert!(HotKey::from_str(&cfg.toggle_window).is_ok());
        assert!(HotKey::from_str(&cfg.toggle_sysproxy).is_ok());
        assert!(HotKey::from_str(&cfg.toggle_tun).is_ok());
        assert!(HotKey::from_str(&cfg.cycle_mode).is_ok());
    }
}
