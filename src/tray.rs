use crate::model::Language;
use global_hotkey::hotkey::{Code, HotKey, Modifiers};
use global_hotkey::{GlobalHotKeyEvent, GlobalHotKeyManager, HotKeyState};
use std::sync::mpsc::{self, Receiver};
use std::thread;
use std::time::Duration;
use tray_icon::menu::{Menu, MenuEvent, MenuId, MenuItem};
use tray_icon::{Icon, TrayIcon, TrayIconBuilder, TrayIconEvent};

pub enum SystemAction {
    ToggleWindow,
    ShowWindow,
    ExitApp,
}

/// Manages System Tray icon + Global Hotkey (`Alt + Space`) using a dedicated background
/// event listener thread that ONLY wakes egui when an actual hotkey/tray event happens
/// (0 periodic repaints -> eliminates OpenGL flickering and keeps idle CPU at 0.0%!).
pub struct SystemIntegration {
    _tray: Option<TrayIcon>,
    _hotkey_manager: Option<GlobalHotKeyManager>,
    action_rx: Receiver<SystemAction>,
}

impl SystemIntegration {
    pub fn init(ctx: egui::Context, lang: Language) -> Self {
        let show_item = MenuItem::new(
            lang.t(
                "Tampilkan Fast Search  (Alt+Space)",
                "Show Fast Search  (Alt+Space)",
            ),
            true,
            None,
        );
        let exit_item = MenuItem::new(lang.t("Keluar", "Exit"), true, None);
        let show_id: MenuId = show_item.id().clone();
        let exit_id: MenuId = exit_item.id().clone();

        let menu = Menu::new();
        let _ = menu.append(&show_item);
        let _ = menu.append(&exit_item);

        let tray = load_tray_icon().and_then(|icon| {
            TrayIconBuilder::new()
                .with_tooltip(lang.t(
                    "Fast Search — Tekan Alt+Space untuk mencari",
                    "Fast Search — Press Alt+Space to search",
                ))
                .with_icon(icon)
                .with_menu(Box::new(menu))
                .build()
                .ok()
        });

        let mut hotkey_id = None;
        let hotkey_manager = GlobalHotKeyManager::new().ok();
        if let Some(ref mgr) = hotkey_manager {
            let hk = HotKey::new(Some(Modifiers::ALT), Code::Space);
            if mgr.register(hk).is_ok() {
                hotkey_id = Some(hk.id());
            }
        }

        let (action_tx, action_rx) = mpsc::channel();
        thread::spawn(move || loop {
            let mut woke = false;

            while let Ok(ev) = GlobalHotKeyEvent::receiver().try_recv() {
                if Some(ev.id) == hotkey_id && ev.state == HotKeyState::Pressed {
                    let _ = action_tx.send(SystemAction::ToggleWindow);
                    woke = true;
                }
            }

            while let Ok(ev) = MenuEvent::receiver().try_recv() {
                if ev.id == show_id {
                    let _ = action_tx.send(SystemAction::ShowWindow);
                    woke = true;
                } else if ev.id == exit_id {
                    let _ = action_tx.send(SystemAction::ExitApp);
                    woke = true;
                }
            }

            while let Ok(ev) = TrayIconEvent::receiver().try_recv() {
                if matches!(ev, TrayIconEvent::DoubleClick { .. }) {
                    let _ = action_tx.send(SystemAction::ShowWindow);
                    woke = true;
                }
            }

            if woke {
                ctx.request_repaint();
            }

            thread::sleep(Duration::from_millis(80));
        });

        Self {
            _tray: tray,
            _hotkey_manager: hotkey_manager,
            action_rx,
        }
    }

    pub fn poll_actions(&self) -> Vec<SystemAction> {
        let mut actions = Vec::new();
        while let Ok(act) = self.action_rx.try_recv() {
            actions.push(act);
        }
        actions
    }
}

fn load_tray_icon() -> Option<Icon> {
    let bytes = include_bytes!("../assets/logo.png");
    let img = image::load_from_memory(bytes)
        .ok()?
        .thumbnail(32, 32)
        .to_rgba8();
    let (w, h) = img.dimensions();
    Icon::from_rgba(img.into_raw(), w, h).ok()
}
