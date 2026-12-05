//! Native macOS application menu bar and global keyboard accelerators (FR-MENU-05).
#![forbid(unsafe_code)]

use crate::Ev;
use muda::{
    AboutMetadata, Menu, MenuEvent, MenuId, MenuItem, PredefinedMenuItem, Submenu,
    accelerator::{Accelerator, Code, Modifiers},
};
use std::sync::Arc;
use tao::event_loop::EventLoopProxy;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MenuAction {
    NewTab,
    CloseTab,
    ReopenTab,
    FocusAddressBar,
    Reload,
    Back,
    Forward,
    Find,
    FindNext,
    FindPrev,
}

impl MenuAction {
    fn id_str(self) -> &'static str {
        match self {
            Self::NewTab => "cora.new_tab",
            Self::CloseTab => "cora.close_tab",
            Self::ReopenTab => "cora.reopen_tab",
            Self::FocusAddressBar => "cora.focus_address",
            Self::Reload => "cora.reload",
            Self::Back => "cora.back",
            Self::Forward => "cora.forward",
            Self::Find => "cora.find",
            Self::FindNext => "cora.find_next",
            Self::FindPrev => "cora.find_prev",
        }
    }

    pub fn from_menu_id(id: &MenuId) -> Option<Self> {
        match id.as_ref() {
            "cora.new_tab" => Some(Self::NewTab),
            "cora.close_tab" => Some(Self::CloseTab),
            "cora.reopen_tab" => Some(Self::ReopenTab),
            "cora.focus_address" => Some(Self::FocusAddressBar),
            "cora.reload" => Some(Self::Reload),
            "cora.back" => Some(Self::Back),
            "cora.forward" => Some(Self::Forward),
            "cora.find" => Some(Self::Find),
            "cora.find_next" => Some(Self::FindNext),
            "cora.find_prev" => Some(Self::FindPrev),
            _ => None,
        }
    }
}

fn item(action: MenuAction, text: &str, mods: Modifiers, code: Code) -> MenuItem {
    MenuItem::with_id(
        action.id_str(),
        text,
        true,
        Some(Accelerator::new(mods, code)),
    )
}

/// Handles to context-sensitive menu items updated as active tab state changes (TC-FR-MENU-05-02).
pub struct MenuHandle {
    back: MenuItem,
    forward: MenuItem,
    reopen_tab: MenuItem,
    find_next: MenuItem,
    find_prev: MenuItem,
}

impl MenuHandle {
    pub fn sync(&self, can_back: bool, can_forward: bool, can_reopen: bool, has_find: bool) {
        self.back.set_enabled(can_back);
        self.forward.set_enabled(can_forward);
        self.reopen_tab.set_enabled(can_reopen);
        self.find_next.set_enabled(has_find);
        self.find_prev.set_enabled(has_find);
    }
}

/// Build and attach the native macOS menu bar; keep the returned `Menu` alive for the app lifetime.
pub fn install_menu(tx: EventLoopProxy<Ev>) -> Result<(Menu, MenuHandle), muda::Error> {
    let menu = Menu::new();

    let app_menu = Submenu::with_items(
        "Cora",
        true,
        &[
            &PredefinedMenuItem::about(
                Some("About Cora"),
                Some(AboutMetadata {
                    name: Some("Cora".into()),
                    version: Some(env!("CARGO_PKG_VERSION").into()),
                    ..Default::default()
                }),
            ),
            &PredefinedMenuItem::separator(),
            &PredefinedMenuItem::hide(Some("Hide Cora")),
            &PredefinedMenuItem::hide_others(Some("Hide Others")),
            &PredefinedMenuItem::show_all(Some("Show All")),
            &PredefinedMenuItem::separator(),
            &PredefinedMenuItem::quit(Some("Quit Cora")),
        ],
    )?;

    let reopen_tab = item(
        MenuAction::ReopenTab,
        "Reopen Closed Tab",
        Modifiers::META | Modifiers::SHIFT,
        Code::KeyT,
    );
    reopen_tab.set_enabled(false);

    let file_menu = Submenu::with_items(
        "File",
        true,
        &[
            &item(MenuAction::NewTab, "New Tab", Modifiers::META, Code::KeyT),
            &reopen_tab,
            &item(
                MenuAction::FocusAddressBar,
                "Open Location...",
                Modifiers::META,
                Code::KeyL,
            ),
            &PredefinedMenuItem::separator(),
            &item(
                MenuAction::CloseTab,
                "Close Tab",
                Modifiers::META,
                Code::KeyW,
            ),
        ],
    )?;

    let find_next = item(
        MenuAction::FindNext,
        "Find Next",
        Modifiers::META,
        Code::KeyG,
    );
    find_next.set_enabled(false);
    let find_prev = item(
        MenuAction::FindPrev,
        "Find Previous",
        Modifiers::META | Modifiers::SHIFT,
        Code::KeyG,
    );
    find_prev.set_enabled(false);

    let edit_menu = Submenu::with_items(
        "Edit",
        true,
        &[
            &PredefinedMenuItem::undo(None),
            &PredefinedMenuItem::redo(None),
            &PredefinedMenuItem::separator(),
            &PredefinedMenuItem::cut(None),
            &PredefinedMenuItem::copy(None),
            &PredefinedMenuItem::paste(None),
            &PredefinedMenuItem::select_all(None),
            &PredefinedMenuItem::separator(),
            &item(MenuAction::Find, "Find...", Modifiers::META, Code::KeyF),
            &find_next,
            &find_prev,
        ],
    )?;

    let view_menu = Submenu::with_items(
        "View",
        true,
        &[&item(
            MenuAction::Reload,
            "Reload Page",
            Modifiers::META,
            Code::KeyR,
        )],
    )?;

    let back = item(MenuAction::Back, "Back", Modifiers::META, Code::BracketLeft);
    back.set_enabled(false);
    let forward = item(
        MenuAction::Forward,
        "Forward",
        Modifiers::META,
        Code::BracketRight,
    );
    forward.set_enabled(false);

    let history_menu = Submenu::with_items("History", true, &[&back, &forward])?;

    let window_menu = Submenu::with_items(
        "Window",
        true,
        &[
            &PredefinedMenuItem::minimize(None),
            &PredefinedMenuItem::zoom(None),
            &PredefinedMenuItem::separator(),
            &PredefinedMenuItem::fullscreen(None),
        ],
    )?;

    menu.append_items(&[
        &app_menu,
        &file_menu,
        &edit_menu,
        &view_menu,
        &history_menu,
        &window_menu,
    ])?;

    MenuEvent::set_event_handler(Some(Arc::new(move |ev: MenuEvent| {
        if let Some(action) = MenuAction::from_menu_id(ev.id()) {
            let _ = tx.send_event(Ev::Menu(action));
        }
    })));
    menu.init_for_nsapp();
    Ok((
        menu,
        MenuHandle {
            back,
            forward,
            reopen_tab,
            find_next,
            find_prev,
        },
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maps_menu_ids_to_actions() {
        for action in [
            MenuAction::NewTab,
            MenuAction::CloseTab,
            MenuAction::ReopenTab,
            MenuAction::FocusAddressBar,
            MenuAction::Reload,
            MenuAction::Back,
            MenuAction::Forward,
            MenuAction::Find,
            MenuAction::FindNext,
            MenuAction::FindPrev,
        ] {
            assert_eq!(
                MenuAction::from_menu_id(&MenuId::new(action.id_str())),
                Some(action)
            );
        }
        assert_eq!(MenuAction::from_menu_id(&MenuId::new("unknown")), None);
    }
}
