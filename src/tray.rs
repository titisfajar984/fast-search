use global_hotkey::hotkey::{Code, HotKey, Modifiers};
use global_hotkey::{GlobalHotKeyEvent, GlobalHotKeyManager, HotKeyState};
use tray_icon::menu::{Menu, MenuEvent, MenuId, MenuItem};
use tray_icon::{Icon, TrayIcon, TrayIconBuilder, TrayIconEvent};

pub enum SystemAction {
    ToggleWindow,
    ShowWindow,
    ExitApp,
}

/// Manages System Tray icon + Global Hotkey (`Alt + Space`) safely.
/// Never panics if another application already owns `Alt + Space`.
pub struct SystemIntegration {
    _tray: Option<TrayIcon>,
    _hotkey_manager: Option<GlobalHotKeyManager>,
    hotkey_id: Option<u32>,
    show_id: MenuId,
    exit_id: MenuId,
    pub hotkey_registered: bool,
}

impl SystemIntegration {
    pub fn init() -> Self {
        let show_item = MenuItem::new("Tampilkan fast-search  (Alt+Space)", true, None);
        let exit_item = MenuItem::new("Keluar", true, None);
        let show_id = show_item.id().clone();
        let exit_id = exit_item.id().clone();

        let menu = Menu::new();
        let _ = menu.append(&show_item);
        let _ = menu.append(&exit_item);

        let tray = load_tray_icon().and_then(|icon| {
            TrayIconBuilder::new()
                .with_tooltip("fast-search — Tekan Alt+Space untuk mencari")
                .with_icon(icon)
                .with_menu(Box::new(menu))
                .build()
                .ok()
        });

        let mut hotkey_registered = false;
        let mut hotkey_id = None;
        let hotkey_manager = GlobalHotKeyManager::new().ok();
        if let Some(ref mgr) = hotkey_manager {
            let hk = HotKey::new(Some(Modifiers::ALT), Code::Space);
            if mgr.register(hk).is_ok() {
                hotkey_registered = true;
                hotkey_id = Some(hk.id());
            }
        }

        Self {
            _tray: tray,
            _hotkey_manager: hotkey_manager,
            hotkey_id,
            show_id,
            exit_id,
            hotkey_registered,
        }
    }

    pub fn poll_actions(&self) -> Vec<SystemAction> {
        let mut actions = Vec::new();

        while let Ok(ev) = GlobalHotKeyEvent::receiver().try_recv() {
            if Some(ev.id) == self.hotkey_id && ev.state == HotKeyState::Pressed {
                actions.push(SystemAction::ToggleWindow);
            }
        }

        while let Ok(ev) = MenuEvent::receiver().try_recv() {
            if ev.id == self.show_id {
                actions.push(SystemAction::ShowWindow);
            } else if ev.id == self.exit_id {
                actions.push(SystemAction::ExitApp);
            }
        }

        while let Ok(ev) = TrayIconEvent::receiver().try_recv() {
            if matches!(ev, TrayIconEvent::DoubleClick { .. }) {
                actions.push(SystemAction::ShowWindow);
            }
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
