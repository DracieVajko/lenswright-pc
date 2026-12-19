//! System tray icon: Show / Hide / Quit, and "close goes to the tray".
//!
//! The tray is polled from the egui update loop through global channels, so
//! no extra event loop or thread is needed. When the tray cannot be created
//! (headless session, missing desktop) the app keeps working and closing the
//! window only minimizes it.

use tray_icon::{
    menu::{Menu, MenuEvent, MenuItem, PredefinedMenuItem},
    ClickType, Icon, TrayIcon, TrayIconBuilder, TrayIconEvent,
};

pub enum TrayEvent {
    Show,
    Hide,
    Quit,
}

pub struct Tray {
    _icon: TrayIcon,
    show_id: tray_icon::menu::MenuId,
    hide_id: tray_icon::menu::MenuId,
    quit_id: tray_icon::menu::MenuId,
}

impl Tray {
    /// Create the tray icon. None when the platform has no usable tray.
    pub fn create() -> Option<Self> {
        let icon_bytes = include_bytes!("../../../../assets/icon/lenswright.256.rgba");
        let icon = Icon::from_rgba(icon_bytes.to_vec(), 256, 256).ok()?;

        let show = MenuItem::new("Show Lenswright", true, None);
        let hide = MenuItem::new("Hide to tray", true, None);
        let sep = PredefinedMenuItem::separator();
        let quit = MenuItem::new("Quit Lenswright", true, None);
        let menu = Menu::new();
        menu.append(&show).ok()?;
        menu.append(&hide).ok()?;
        menu.append(&sep).ok()?;
        menu.append(&quit).ok()?;

        let icon = TrayIconBuilder::new()
            .with_menu(Box::new(menu))
            .with_icon(icon)
            .with_tooltip("Lenswright - local AI server")
            .build()
            .ok()?;

        Some(Self {
            _icon: icon,
            show_id: show.id().clone(),
            hide_id: hide.id().clone(),
            quit_id: quit.id().clone(),
        })
    }

    /// Drain pending tray events (menu clicks and left clicks on the icon).
    pub fn poll(&self) -> Option<TrayEvent> {
        while let Ok(event) = MenuEvent::receiver().try_recv() {
            if event.id == self.show_id {
                return Some(TrayEvent::Show);
            }
            if event.id == self.hide_id {
                return Some(TrayEvent::Hide);
            }
            if event.id == self.quit_id {
                return Some(TrayEvent::Quit);
            }
        }
        while let Ok(event) = TrayIconEvent::receiver().try_recv() {
            if event.click_type == ClickType::Left {
                return Some(TrayEvent::Show);
            }
        }
        None
    }
}
