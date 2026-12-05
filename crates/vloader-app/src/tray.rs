use tray_icon::{
    menu::{Menu, MenuItem},
    Icon, TrayIcon, TrayIconBuilder,
};

pub struct TrayState {
    pub _tray: TrayIcon,
    pub show_id: tray_icon::menu::MenuId,
    pub quit_id: tray_icon::menu::MenuId,
}

pub fn load_app_icon_rgba_32() -> Option<Vec<u8>> {
    let img = image::load_from_memory(include_bytes!("../vloader_32.png")).ok()?;
    Some(img.to_rgba8().into_raw())
}

pub fn create_tray_icon() -> Option<TrayState> {
    let rgba = load_app_icon_rgba_32()?;
    let icon = Icon::from_rgba(rgba, 32, 32).ok()?;
    let menu = Menu::new();
    let show_item = MenuItem::new("Show Vloader", true, None);
    let quit_item = MenuItem::new("Quit Vloader", true, None);
    let show_id = show_item.id().clone();
    let quit_id = quit_item.id().clone();
    let _ = menu.append(&show_item);
    let _ = menu.append(&quit_item);

    let tray = TrayIconBuilder::new()
        .with_menu(Box::new(menu))
        .with_tooltip("Vloader")
        .with_icon(icon)
        .build()
        .ok()?;

    Some(TrayState {
        _tray: tray,
        show_id,
        quit_id,
    })
}
