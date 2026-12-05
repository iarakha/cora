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
    NewPrivateWindow,
    CloseTab,
    ReopenTab,
    FocusAddressBar,
    SavePage,
    PrintPage,
    ViewSource,
    Reload,
    Back,
    Forward,
    Find,
    FindNext,
    FindPrev,
    ToggleSidebar,
    CommandPalette,
    TabOverview,
    TabPrev,
    TabNext,
    TabJump(u8),
    OpenHistory,
    ClearData,
    AddBookmark,
    OpenBookmarks,
    OpenDownloads,
    OpenSettings,
    ZoomIn,
    ZoomOut,
    ZoomReset,
    ToggleSplit,
    TogglePip,
}

impl MenuAction {
    fn id_str(self) -> &'static str {
        match self {
            Self::NewTab => "cora.new_tab",
            Self::NewPrivateWindow => "cora.new_private",
            Self::CloseTab => "cora.close_tab",
            Self::ReopenTab => "cora.reopen_tab",
            Self::FocusAddressBar => "cora.focus_address",
            Self::SavePage => "cora.save_page",
            Self::PrintPage => "cora.print_page",
            Self::ViewSource => "cora.view_source",
            Self::Reload => "cora.reload",
            Self::Back => "cora.back",
            Self::Forward => "cora.forward",
            Self::Find => "cora.find",
            Self::FindNext => "cora.find_next",
            Self::FindPrev => "cora.find_prev",
            Self::ToggleSidebar => "cora.toggle_sidebar",
            Self::CommandPalette => "cora.command_palette",
            Self::TabOverview => "cora.tab_overview",
            Self::TabPrev => "cora.tab_prev",
            Self::TabNext => "cora.tab_next",
            Self::TabJump(1) => "cora.tab_1",
            Self::TabJump(2) => "cora.tab_2",
            Self::TabJump(3) => "cora.tab_3",
            Self::TabJump(4) => "cora.tab_4",
            Self::TabJump(5) => "cora.tab_5",
            Self::TabJump(6) => "cora.tab_6",
            Self::TabJump(7) => "cora.tab_7",
            Self::TabJump(8) => "cora.tab_8",
            Self::TabJump(_) => "cora.tab_9",
            Self::OpenHistory => "cora.open_history",
            Self::ClearData => "cora.clear_data",
            Self::AddBookmark => "cora.add_bookmark",
            Self::OpenBookmarks => "cora.open_bookmarks",
            Self::OpenDownloads => "cora.open_downloads",
            Self::OpenSettings => "cora.open_settings",
            Self::ZoomIn => "cora.zoom_in",
            Self::ZoomOut => "cora.zoom_out",
            Self::ZoomReset => "cora.zoom_reset",
            Self::ToggleSplit => "cora.toggle_split",
            Self::TogglePip => "cora.toggle_pip",
        }
    }

    pub fn from_menu_id(id: &MenuId) -> Option<Self> {
        match id.as_ref() {
            "cora.new_tab" => Some(Self::NewTab),
            "cora.new_private" => Some(Self::NewPrivateWindow),
            "cora.close_tab" => Some(Self::CloseTab),
            "cora.reopen_tab" => Some(Self::ReopenTab),
            "cora.focus_address" => Some(Self::FocusAddressBar),
            "cora.save_page" => Some(Self::SavePage),
            "cora.print_page" => Some(Self::PrintPage),
            "cora.view_source" => Some(Self::ViewSource),
            "cora.reload" => Some(Self::Reload),
            "cora.back" => Some(Self::Back),
            "cora.forward" => Some(Self::Forward),
            "cora.find" => Some(Self::Find),
            "cora.find_next" => Some(Self::FindNext),
            "cora.find_prev" => Some(Self::FindPrev),
            "cora.toggle_sidebar" => Some(Self::ToggleSidebar),
            "cora.command_palette" => Some(Self::CommandPalette),
            "cora.tab_overview" => Some(Self::TabOverview),
            "cora.tab_prev" => Some(Self::TabPrev),
            "cora.tab_next" => Some(Self::TabNext),
            "cora.tab_1" => Some(Self::TabJump(1)),
            "cora.tab_2" => Some(Self::TabJump(2)),
            "cora.tab_3" => Some(Self::TabJump(3)),
            "cora.tab_4" => Some(Self::TabJump(4)),
            "cora.tab_5" => Some(Self::TabJump(5)),
            "cora.tab_6" => Some(Self::TabJump(6)),
            "cora.tab_7" => Some(Self::TabJump(7)),
            "cora.tab_8" => Some(Self::TabJump(8)),
            "cora.tab_9" => Some(Self::TabJump(9)),
            "cora.open_history" => Some(Self::OpenHistory),
            "cora.clear_data" => Some(Self::ClearData),
            "cora.add_bookmark" => Some(Self::AddBookmark),
            "cora.open_bookmarks" => Some(Self::OpenBookmarks),
            "cora.open_downloads" => Some(Self::OpenDownloads),
            "cora.open_settings" => Some(Self::OpenSettings),
            "cora.zoom_in" => Some(Self::ZoomIn),
            "cora.zoom_out" => Some(Self::ZoomOut),
            "cora.zoom_reset" => Some(Self::ZoomReset),
            "cora.toggle_split" => Some(Self::ToggleSplit),
            "cora.toggle_pip" => Some(Self::TogglePip),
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
            &item(
                MenuAction::OpenSettings,
                "Settings...",
                Modifiers::META,
                Code::Comma,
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

    let save_page = item(
        MenuAction::SavePage,
        "Save Page As...",
        Modifiers::META,
        Code::KeyS,
    );

    let file_menu = Submenu::with_items(
        "File",
        true,
        &[
            &item(MenuAction::NewTab, "New Tab", Modifiers::META, Code::KeyT),
            &item(
                MenuAction::NewPrivateWindow,
                "New Private Window",
                Modifiers::META | Modifiers::SHIFT,
                Code::KeyN,
            ),
            &reopen_tab,
            &item(
                MenuAction::FocusAddressBar,
                "Open Location...",
                Modifiers::META,
                Code::KeyL,
            ),
            &item(
                MenuAction::CommandPalette,
                "Command Palette...",
                Modifiers::META,
                Code::KeyK,
            ),
            &PredefinedMenuItem::separator(),
            &save_page,
            &item(
                MenuAction::PrintPage,
                "Print...",
                Modifiers::META,
                Code::KeyP,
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
        &[
            &item(
                MenuAction::ToggleSidebar,
                "Toggle Sidebar",
                Modifiers::META | Modifiers::SHIFT,
                Code::KeyS,
            ),
            &item(
                MenuAction::TabOverview,
                "Show All Tabs",
                Modifiers::META | Modifiers::SHIFT,
                Code::KeyA,
            ),
            &item(
                MenuAction::ToggleSplit,
                "Toggle Split View",
                Modifiers::META | Modifiers::ALT,
                Code::KeyS,
            ),
            &item(
                MenuAction::TogglePip,
                "Picture in Picture",
                Modifiers::META | Modifiers::ALT,
                Code::KeyP,
            ),
            &PredefinedMenuItem::separator(),
            &item(MenuAction::ZoomIn, "Zoom In", Modifiers::META, Code::Equal),
            &item(
                MenuAction::ZoomOut,
                "Zoom Out",
                Modifiers::META,
                Code::Minus,
            ),
            &item(
                MenuAction::ZoomReset,
                "Actual Size",
                Modifiers::META,
                Code::Digit0,
            ),
            &PredefinedMenuItem::separator(),
            &item(
                MenuAction::ViewSource,
                "View Page Source",
                Modifiers::META | Modifiers::ALT,
                Code::KeyU,
            ),
            &item(
                MenuAction::Reload,
                "Reload Page",
                Modifiers::META,
                Code::KeyR,
            ),
        ],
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

    let history_menu = Submenu::with_items(
        "History",
        true,
        &[
            &back,
            &forward,
            &PredefinedMenuItem::separator(),
            &item(
                MenuAction::OpenHistory,
                "Show All History",
                Modifiers::META,
                Code::KeyY,
            ),
            &item(
                MenuAction::ClearData,
                "Clear Browsing Data...",
                Modifiers::META | Modifiers::SHIFT,
                Code::Backspace,
            ),
        ],
    )?;

    let bookmarks_menu = Submenu::with_items(
        "Bookmarks",
        true,
        &[
            &item(
                MenuAction::AddBookmark,
                "Bookmark This Page...",
                Modifiers::META,
                Code::KeyD,
            ),
            &item(
                MenuAction::OpenBookmarks,
                "Bookmark Manager",
                Modifiers::META | Modifiers::ALT,
                Code::KeyB,
            ),
        ],
    )?;

    let j1 = item(
        MenuAction::TabJump(1),
        "Tab 1",
        Modifiers::META,
        Code::Digit1,
    );
    let j2 = item(
        MenuAction::TabJump(2),
        "Tab 2",
        Modifiers::META,
        Code::Digit2,
    );
    let j3 = item(
        MenuAction::TabJump(3),
        "Tab 3",
        Modifiers::META,
        Code::Digit3,
    );
    let j4 = item(
        MenuAction::TabJump(4),
        "Tab 4",
        Modifiers::META,
        Code::Digit4,
    );
    let j5 = item(
        MenuAction::TabJump(5),
        "Tab 5",
        Modifiers::META,
        Code::Digit5,
    );
    let j6 = item(
        MenuAction::TabJump(6),
        "Tab 6",
        Modifiers::META,
        Code::Digit6,
    );
    let j7 = item(
        MenuAction::TabJump(7),
        "Tab 7",
        Modifiers::META,
        Code::Digit7,
    );
    let j8 = item(
        MenuAction::TabJump(8),
        "Tab 8",
        Modifiers::META,
        Code::Digit8,
    );
    let j9 = item(
        MenuAction::TabJump(9),
        "Last Tab",
        Modifiers::META,
        Code::Digit9,
    );

    let window_menu = Submenu::with_items(
        "Window",
        true,
        &[
            &PredefinedMenuItem::minimize(None),
            &PredefinedMenuItem::zoom(None),
            &PredefinedMenuItem::separator(),
            &item(
                MenuAction::TabPrev,
                "Select Previous Tab",
                Modifiers::META | Modifiers::SHIFT,
                Code::BracketLeft,
            ),
            &item(
                MenuAction::TabNext,
                "Select Next Tab",
                Modifiers::META | Modifiers::SHIFT,
                Code::BracketRight,
            ),
            &j1,
            &j2,
            &j3,
            &j4,
            &j5,
            &j6,
            &j7,
            &j8,
            &j9,
            &PredefinedMenuItem::separator(),
            &item(
                MenuAction::OpenDownloads,
                "Downloads",
                Modifiers::META | Modifiers::SHIFT,
                Code::KeyJ,
            ),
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
        &bookmarks_menu,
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
            MenuAction::NewPrivateWindow,
            MenuAction::CloseTab,
            MenuAction::ReopenTab,
            MenuAction::FocusAddressBar,
            MenuAction::Reload,
            MenuAction::Back,
            MenuAction::Forward,
            MenuAction::Find,
            MenuAction::FindNext,
            MenuAction::FindPrev,
            MenuAction::SavePage,
            MenuAction::PrintPage,
            MenuAction::ViewSource,
            MenuAction::ToggleSidebar,
            MenuAction::CommandPalette,
            MenuAction::TabOverview,
            MenuAction::TabPrev,
            MenuAction::TabNext,
            MenuAction::TabJump(1),
            MenuAction::TabJump(9),
            MenuAction::OpenHistory,
            MenuAction::ClearData,
            MenuAction::AddBookmark,
            MenuAction::OpenBookmarks,
            MenuAction::OpenDownloads,
            MenuAction::OpenSettings,
            MenuAction::ZoomIn,
            MenuAction::ZoomOut,
            MenuAction::ZoomReset,
            MenuAction::ToggleSplit,
            MenuAction::TogglePip,
        ] {
            assert_eq!(
                MenuAction::from_menu_id(&MenuId::new(action.id_str())),
                Some(action)
            );
        }
        assert_eq!(MenuAction::from_menu_id(&MenuId::new("unknown")), None);
    }
}
