#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod core;
mod hotkeys;
mod state;
mod tray;
mod ui;

use std::cell::Cell;
use std::rc::Rc;

use gpui_kit::component::TitleBar;
use gpui_kit::*;

use crate::hotkeys::{HotkeyAction, HotkeyHandle};
use crate::state::AppState;
use crate::tray::{TrayAction, TrayHandle};
use crate::ui::MainView;

fn main() {
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("info")).init();

    if let Err(err) = core::paths::ensure_dirs() {
        log::error!("failed to initialize app directories: {err:#}");
    }

    gpui_kit::application()
        .with_assets(gpui_kit::assets::Assets)
        .run(move |cx| {
            gpui_kit::init(cx);

            let state = cx.new(AppState::new);
            let quit_state = state.clone();
            cx.on_app_quit(move |cx| {
                quit_state.update(cx, |s, _| s.shutdown());
                async {}
            })
            .detach();

            let (init_mode, init_sysproxy, init_tun, init_hotkeys) = {
                let s = state.read(cx);
                (
                    s.settings.mode,
                    s.settings.system_proxy,
                    s.settings.tun_enable,
                    s.settings.hotkeys.clone(),
                )
            };

            // System tray
            let tray_setup = match TrayHandle::new(init_mode, init_sysproxy, init_tun) {
                Ok((handle, rx)) => Some((Rc::new(handle), rx)),
                Err(err) => {
                    log::warn!("system tray unavailable: {err:#}");
                    None
                }
            };
            let has_tray = tray_setup.is_some();

            if let Some((tray, rx)) = tray_setup {
                let tray_sync = tray.clone();
                cx.observe(&state, move |state, cx| {
                    let s = state.read(cx);
                    tray_sync.sync(s.settings.mode, s.settings.system_proxy, s.settings.tun_enable);
                })
                .detach();

                let state_tray = state.clone();
                cx.spawn(async move |cx| {
                    let _keep_alive = tray;
                    while let Ok(action) = rx.recv().await {
                        cx.update(|cx| match action {
                            TrayAction::ShowWindow => {
                                cx.activate(true);
                                if let Some(win) = cx.windows().into_iter().next() {
                                    let _ = win.update(cx, |_, window, _| {
                                        window.activate_window();
                                    });
                                }
                            }
                            TrayAction::SetMode(mode) => {
                                state_tray.update(cx, |s, cx| s.set_mode_from_tray(mode, cx));
                            }
                            TrayAction::ToggleSystemProxy => {
                                state_tray.update(cx, |s, cx| s.toggle_system_proxy_from_tray(cx));
                            }
                            TrayAction::ToggleTun => {
                                state_tray.update(cx, |s, cx| s.toggle_tun_from_tray(cx));
                            }
                            TrayAction::Quit => {
                                cx.quit();
                            }
                        });
                    }
                })
                .detach();
            }

            // Global hotkeys
            match HotkeyHandle::new(&init_hotkeys) {
                Ok((handle, rx)) => {
                    let handle = Rc::new(handle);
                    let handle_sync = handle.clone();
                    let last_rev = Rc::new(Cell::new(0u64));
                    cx.observe(&state, move |state, cx| {
                        let s = state.read(cx);
                        if s.hotkey_revision != last_rev.get() {
                            last_rev.set(s.hotkey_revision);
                            let errs = handle_sync.apply(&s.settings.hotkeys);
                            for e in errs {
                                log::warn!("hotkey error: {e}");
                            }
                        }
                    })
                    .detach();

                    let state_hk = state.clone();
                    cx.spawn(async move |cx| {
                        let _keep_alive = handle;
                        while let Ok(action) = rx.recv().await {
                            cx.update(|cx| match action {
                                HotkeyAction::ToggleWindow => {
                                    if let Some(win) = cx.windows().into_iter().next() {
                                        let _ = win.update(cx, |_, window, cx| {
                                            if window.is_window_active() {
                                                window.minimize_window();
                                            } else {
                                                cx.activate(true);
                                                window.activate_window();
                                            }
                                        });
                                    }
                                }
                                HotkeyAction::ToggleSystemProxy => {
                                    state_hk
                                        .update(cx, |s, cx| s.toggle_system_proxy_from_tray(cx));
                                }
                                HotkeyAction::ToggleTun => {
                                    state_hk.update(cx, |s, cx| s.toggle_tun_from_tray(cx));
                                }
                                HotkeyAction::CycleMode => {
                                    state_hk.update(cx, |s, cx| s.cycle_mode_from_tray(cx));
                                }
                            });
                        }
                    })
                    .detach();
                }
                Err(err) => {
                    log::warn!("global hotkeys unavailable: {err:#}");
                }
            }

            let bounds = Bounds::centered(None, size(px(1100.), px(740.)), cx);
            let options = WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                ..TitleBar::window_options()
            };

            let state_close = state.clone();
            gpui_kit::open_window(options, cx, move |window, cx| {
                window.on_window_should_close(cx, move |window, cx| {
                    if has_tray && state_close.read(cx).settings.close_to_tray {
                        window.minimize_window();
                        false
                    } else {
                        true
                    }
                });
                cx.new(|cx| MainView::new(state, window, cx))
            })
            .detach_and_log_err(cx);
        });
}
