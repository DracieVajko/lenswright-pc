//! System tray icon: Show / Hide / Quit, and "close goes to the tray".
//!
//! The tray is polled from the egui update loop through global channels, so
//! no extra event loop or thread is needed. Windows does not repaint a hidden
//! window, so there the clicks are handled right away instead. When the tray cannot be created
//! (headless session, missing desktop) the app keeps working and closing the
//! window only minimizes it.

use tray_icon::{
    menu::{Menu, MenuEvent, MenuItem, PredefinedMenuItem},
    ClickType, Icon, TrayIcon, TrayIconBuilder, TrayIconEvent,
};

#[cfg(not(windows))]
pub enum TrayEvent {
    Show,
    Hide,
    Quit,
}

pub struct Tray {
    _icon: TrayIcon,
    #[cfg(not(windows))]
    show_id: tray_icon::menu::MenuId,
    #[cfg(not(windows))]
    hide_id: tray_icon::menu::MenuId,
    #[cfg(not(windows))]
    quit_id: tray_icon::menu::MenuId,
}

impl Tray {
    /// Create the tray icon. None when the platform has no usable tray.
    pub fn create() -> Option<Self> {
        let icon_bytes = include_bytes!("../../../../assets/icon/lenswright.256.rgba");
        let icon = Icon::from_rgba(icon_bytes.to_vec(), 256, 256).ok()?;

        let show = MenuItem::new(crate::i18n::tr("Show Lenswright"), true, None);
        let hide = MenuItem::new(crate::i18n::tr("Hide to tray"), true, None);
        let sep = PredefinedMenuItem::separator();
        let quit = MenuItem::new(crate::i18n::tr("Quit Lenswright"), true, None);
        let menu = Menu::new();
        menu.append(&show).ok()?;
        menu.append(&hide).ok()?;
        menu.append(&sep).ok()?;
        menu.append(&quit).ok()?;

        let icon = TrayIconBuilder::new()
            .with_menu(Box::new(menu))
            .with_icon(icon)
            .with_tooltip("Lenswright")
            .build()
            .ok()?;

        #[cfg(windows)]
        handle_clicks_natively(show.id().clone(), hide.id().clone(), quit.id().clone());

        Some(Self {
            _icon: icon,
            #[cfg(not(windows))]
            show_id: show.id().clone(),
            #[cfg(not(windows))]
            hide_id: hide.id().clone(),
            #[cfg(not(windows))]
            quit_id: quit.id().clone(),
        })
    }

    #[cfg(not(windows))]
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

/// Act on tray clicks as they happen, also while the window is hidden.
#[cfg(windows)]
fn handle_clicks_natively(
    show: tray_icon::menu::MenuId,
    hide: tray_icon::menu::MenuId,
    quit: tray_icon::menu::MenuId,
) {
    use crate::desktop::native_window;
    MenuEvent::set_event_handler(Some(move |event: MenuEvent| {
        if event.id == show {
            native_window::show();
        } else if event.id == hide {
            native_window::hide();
        } else if event.id == quit {
            native_window::quit();
        }
    }));
    TrayIconEvent::set_event_handler(Some(|event: TrayIconEvent| {
        if event.click_type == ClickType::Left {
            native_window::show();
        }
    }));
}
