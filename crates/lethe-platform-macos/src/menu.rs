//! Native macOS application menu bar and global keyboard accelerators (FR-MENU-05).
#![forbid(unsafe_code)]

use crate::Ev;
use muda::{
    AboutMetadata, CheckMenuItem, Menu, MenuEvent, MenuId, MenuItem, PredefinedMenuItem, Submenu,
    accelerator::{Accelerator, Code, Modifiers},
};
use std::sync::Arc;
use tao::event_loop::EventLoopProxy;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MenuAction {
    NewTab,
    NewPrivateWindow,
    CloseTab,
    CloseWindow,
    ReopenTab,
    FocusAddressBar,
    SavePage,
    PrintPage,
    ViewSource,
    Reload,
    /// Reload without the cache (U-11).
    ReloadNoCache,
    Stop,
    /// Copy the address of the page in use (U-11).
    CopyLink,
    /// A new normal window (U-11).
    NewWindow,
    /// Open the Web Inspector for the page in use; developer mode only (U-17).
    WebInspector,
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
    OpenArchivedTabs,
    OpenTaskManager,
    ClearData,
    AddBookmark,
    OpenBookmarks,
    OpenDownloads,
    OpenSettings,
    ZoomIn,
    ZoomOut,
    ZoomReset,
    ToggleSplit,
    /// Resize the split panes without the mouse: `10` and `-10` move the divider, `0` evens them.
    SplitResize(i8),
    TogglePip,
    /// Index into the profile list (0 based, at most `PROFILE_ITEM_IDS.len()`).
    ProfileSwitch(u8),
    ProfileNew,
    ProfileManage,
}

/// Menu ids for the dynamic Profiles submenu, one per profile slot.
const PROFILE_ITEM_IDS: [&str; 16] = [
    "lethe.profile_0",
    "lethe.profile_1",
    "lethe.profile_2",
    "lethe.profile_3",
    "lethe.profile_4",
    "lethe.profile_5",
    "lethe.profile_6",
    "lethe.profile_7",
    "lethe.profile_8",
    "lethe.profile_9",
    "lethe.profile_10",
    "lethe.profile_11",
    "lethe.profile_12",
    "lethe.profile_13",
    "lethe.profile_14",
    "lethe.profile_15",
];

impl MenuAction {
    fn id_str(self) -> &'static str {
        match self {
            Self::NewTab => "lethe.new_tab",
            Self::NewPrivateWindow => "lethe.new_private",
            Self::CloseTab => "lethe.close_tab",
            Self::CloseWindow => "lethe.close_window",
            Self::ReopenTab => "lethe.reopen_tab",
            Self::FocusAddressBar => "lethe.focus_address",
            Self::SavePage => "lethe.save_page",
            Self::PrintPage => "lethe.print_page",
            Self::ViewSource => "lethe.view_source",
            Self::Reload => "lethe.reload",
            Self::ReloadNoCache => "lethe.reload_no_cache",
            Self::Stop => "lethe.stop",
            Self::CopyLink => "lethe.copy_link",
            Self::NewWindow => "lethe.new_window",
            Self::WebInspector => "lethe.web_inspector",
            Self::Back => "lethe.back",
            Self::Forward => "lethe.forward",
            Self::Find => "lethe.find",
            Self::FindNext => "lethe.find_next",
            Self::FindPrev => "lethe.find_prev",
            Self::ToggleSidebar => "lethe.toggle_sidebar",
            Self::CommandPalette => "lethe.command_palette",
            Self::TabOverview => "lethe.tab_overview",
            Self::TabPrev => "lethe.tab_prev",
            Self::TabNext => "lethe.tab_next",
            Self::TabJump(1) => "lethe.tab_1",
            Self::TabJump(2) => "lethe.tab_2",
            Self::TabJump(3) => "lethe.tab_3",
            Self::TabJump(4) => "lethe.tab_4",
            Self::TabJump(5) => "lethe.tab_5",
            Self::TabJump(6) => "lethe.tab_6",
            Self::TabJump(7) => "lethe.tab_7",
            Self::TabJump(8) => "lethe.tab_8",
            Self::TabJump(_) => "lethe.tab_9",
            Self::OpenHistory => "lethe.open_history",
            Self::OpenArchivedTabs => "lethe.open_archived_tabs",
            Self::OpenTaskManager => "lethe.open_task_manager",
            Self::ClearData => "lethe.clear_data",
            Self::AddBookmark => "lethe.add_bookmark",
            Self::OpenBookmarks => "lethe.open_bookmarks",
            Self::OpenDownloads => "lethe.open_downloads",
            Self::OpenSettings => "lethe.open_settings",
            Self::ZoomIn => "lethe.zoom_in",
            Self::ZoomOut => "lethe.zoom_out",
            Self::ZoomReset => "lethe.zoom_reset",
            Self::ToggleSplit => "lethe.toggle_split",
            Self::SplitResize(0) => "lethe.split_even",
            Self::SplitResize(n) if n > 0 => "lethe.split_widen_left",
            Self::SplitResize(_) => "lethe.split_widen_right",
            Self::TogglePip => "lethe.toggle_pip",
            Self::ProfileSwitch(n) => {
                PROFILE_ITEM_IDS[usize::from(n).min(PROFILE_ITEM_IDS.len() - 1)]
            }
            Self::ProfileNew => "lethe.profile_new",
            Self::ProfileManage => "lethe.profile_manage",
        }
    }

    pub fn from_menu_id(id: &MenuId) -> Option<Self> {
        match id.as_ref() {
            "lethe.new_tab" => Some(Self::NewTab),
            "lethe.new_private" => Some(Self::NewPrivateWindow),
            "lethe.close_tab" => Some(Self::CloseTab),
            "lethe.close_window" => Some(Self::CloseWindow),
            "lethe.reopen_tab" => Some(Self::ReopenTab),
            "lethe.focus_address" => Some(Self::FocusAddressBar),
            "lethe.save_page" => Some(Self::SavePage),
            "lethe.print_page" => Some(Self::PrintPage),
            "lethe.view_source" => Some(Self::ViewSource),
            "lethe.reload" => Some(Self::Reload),
            "lethe.reload_no_cache" => Some(Self::ReloadNoCache),
            "lethe.stop" => Some(Self::Stop),
            "lethe.copy_link" => Some(Self::CopyLink),
            "lethe.new_window" => Some(Self::NewWindow),
            "lethe.web_inspector" => Some(Self::WebInspector),
            "lethe.back" => Some(Self::Back),
            "lethe.forward" => Some(Self::Forward),
            "lethe.find" => Some(Self::Find),
            "lethe.find_next" => Some(Self::FindNext),
            "lethe.find_prev" => Some(Self::FindPrev),
            "lethe.toggle_sidebar" => Some(Self::ToggleSidebar),
            "lethe.command_palette" => Some(Self::CommandPalette),
            "lethe.tab_overview" => Some(Self::TabOverview),
            "lethe.tab_prev" => Some(Self::TabPrev),
            "lethe.tab_next" => Some(Self::TabNext),
            "lethe.tab_1" => Some(Self::TabJump(1)),
            "lethe.tab_2" => Some(Self::TabJump(2)),
            "lethe.tab_3" => Some(Self::TabJump(3)),
            "lethe.tab_4" => Some(Self::TabJump(4)),
            "lethe.tab_5" => Some(Self::TabJump(5)),
            "lethe.tab_6" => Some(Self::TabJump(6)),
            "lethe.tab_7" => Some(Self::TabJump(7)),
            "lethe.tab_8" => Some(Self::TabJump(8)),
            "lethe.tab_9" => Some(Self::TabJump(9)),
            "lethe.open_history" => Some(Self::OpenHistory),
            "lethe.open_archived_tabs" => Some(Self::OpenArchivedTabs),
            "lethe.open_task_manager" => Some(Self::OpenTaskManager),
            "lethe.clear_data" => Some(Self::ClearData),
            "lethe.add_bookmark" => Some(Self::AddBookmark),
            "lethe.open_bookmarks" => Some(Self::OpenBookmarks),
            "lethe.open_downloads" => Some(Self::OpenDownloads),
            "lethe.open_settings" => Some(Self::OpenSettings),
            "lethe.zoom_in" => Some(Self::ZoomIn),
            "lethe.zoom_out" => Some(Self::ZoomOut),
            "lethe.zoom_reset" => Some(Self::ZoomReset),
            "lethe.toggle_split" => Some(Self::ToggleSplit),
            "lethe.split_even" => Some(Self::SplitResize(0)),
            "lethe.split_widen_left" => Some(Self::SplitResize(10)),
            "lethe.split_widen_right" => Some(Self::SplitResize(-10)),
            "lethe.toggle_pip" => Some(Self::TogglePip),
            "lethe.profile_new" => Some(Self::ProfileNew),
            "lethe.profile_manage" => Some(Self::ProfileManage),
            other => other
                .strip_prefix("lethe.profile_")
                .and_then(|n| n.parse::<u8>().ok())
                .filter(|n| usize::from(*n) < PROFILE_ITEM_IDS.len())
                .map(Self::ProfileSwitch),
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
    toggle_sidebar: MenuItem,
    web_inspector: MenuItem,
    profiles: Submenu,
}

impl MenuHandle {
    pub fn sync(&self, can_back: bool, can_forward: bool, can_reopen: bool, has_find: bool) {
        self.back.set_enabled(can_back);
        self.forward.set_enabled(can_forward);
        self.reopen_tab.set_enabled(can_reopen);
        self.find_next.set_enabled(has_find);
        self.find_prev.set_enabled(has_find);
    }

    /// View > Web Inspector works only in developer mode (U-17).
    pub fn set_web_inspector_enabled(&self, enabled: bool) {
        self.web_inspector.set_enabled(enabled);
    }

    /// Settings > Auto-hide sidebar = "Never" keeps the sidebar open, so View > Toggle Sidebar (Cmd+S) is disabled.
    pub fn set_sidebar_toggle_enabled(&self, enabled: bool) {
        self.toggle_sidebar.set_enabled(enabled);
    }

    /// Rebuild the Profiles menu: one checked row per profile (the active one ticked), then
    /// New Profile and Manage Profiles. `profiles` holds `(name, is_active)` in list order.
    pub fn set_profiles(&self, profiles: &[(String, bool)]) {
        while self.profiles.remove_at(0).is_some() {}
        for (i, (name, active)) in profiles.iter().take(PROFILE_ITEM_IDS.len()).enumerate() {
            let row = CheckMenuItem::with_id(PROFILE_ITEM_IDS[i], name, true, *active, None);
            let _ = self.profiles.append(&row);
        }
        if !profiles.is_empty() {
            let _ = self.profiles.append(&PredefinedMenuItem::separator());
        }
        let _ = self.profiles.append(&MenuItem::with_id(
            MenuAction::ProfileNew.id_str(),
            "New Profile\u{2026}",
            true,
            None,
        ));
        let _ = self.profiles.append(&MenuItem::with_id(
            MenuAction::ProfileManage.id_str(),
            "Manage Profiles\u{2026}",
            true,
            None,
        ));
    }
}

/// Build and attach the native macOS menu bar; keep the returned `Menu` alive for the app lifetime.
pub fn install_menu(tx: EventLoopProxy<Ev>) -> Result<(Menu, MenuHandle), muda::Error> {
    let menu = Menu::new();

    let app_menu = Submenu::with_items(
        "Lethe",
        true,
        &[
            &PredefinedMenuItem::about(
                Some("About Lethe"),
                Some(AboutMetadata {
                    name: Some("Lethe".into()),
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
            &PredefinedMenuItem::hide(Some("Hide Lethe")),
            &PredefinedMenuItem::hide_others(Some("Hide Others")),
            &PredefinedMenuItem::show_all(Some("Show All")),
            &PredefinedMenuItem::separator(),
            &PredefinedMenuItem::quit(Some("Quit Lethe")),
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
        Modifiers::META | Modifiers::SHIFT,
        Code::KeyS,
    );

    let file_menu = Submenu::with_items(
        "File",
        true,
        &[
            &item(MenuAction::NewTab, "New Tab", Modifiers::META, Code::KeyT),
            &item(
                MenuAction::NewWindow,
                "New Window",
                Modifiers::META,
                Code::KeyN,
            ),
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
            &item(
                MenuAction::CloseWindow,
                "Close Window",
                Modifiers::META | Modifiers::SHIFT,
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
            &item(
                MenuAction::CopyLink,
                "Copy Page Link",
                Modifiers::META | Modifiers::SHIFT,
                Code::KeyC,
            ),
            &PredefinedMenuItem::separator(),
            &item(MenuAction::Find, "Find...", Modifiers::META, Code::KeyF),
            &find_next,
            &find_prev,
        ],
    )?;

    let web_inspector = item(
        MenuAction::WebInspector,
        "Web Inspector",
        Modifiers::META | Modifiers::ALT,
        Code::KeyI,
    );
    web_inspector.set_enabled(false);
    let toggle_sidebar = item(
        MenuAction::ToggleSidebar,
        "Toggle Sidebar",
        Modifiers::META,
        Code::KeyS,
    );
    let view_menu = Submenu::with_items(
        "View",
        true,
        &[
            &toggle_sidebar,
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
            &MenuItem::with_id(
                MenuAction::SplitResize(10).id_str(),
                "Split: Widen Left Pane",
                true,
                None,
            ),
            &MenuItem::with_id(
                MenuAction::SplitResize(-10).id_str(),
                "Split: Widen Right Pane",
                true,
                None,
            ),
            &MenuItem::with_id(
                MenuAction::SplitResize(0).id_str(),
                "Split: Equal Panes",
                true,
                None,
            ),
            &item(
                MenuAction::OpenTaskManager,
                "Task Manager",
                Modifiers::SHIFT,
                Code::Escape,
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
            &web_inspector,
            &item(
                MenuAction::Reload,
                "Reload Page",
                Modifiers::META,
                Code::KeyR,
            ),
            &item(
                MenuAction::ReloadNoCache,
                "Reload Without Cache",
                Modifiers::META | Modifiers::SHIFT,
                Code::KeyR,
            ),
            &item(MenuAction::Stop, "Stop", Modifiers::META, Code::Period),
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
                MenuAction::OpenArchivedTabs,
                "Archived Tabs",
                Modifiers::META | Modifiers::SHIFT,
                Code::KeyE,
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

    let profiles_menu = Submenu::new("Profiles", true);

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
        &profiles_menu,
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
            toggle_sidebar,
            web_inspector,
            profiles: profiles_menu,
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
            MenuAction::CloseWindow,
            MenuAction::ReopenTab,
            MenuAction::FocusAddressBar,
            MenuAction::Reload,
            MenuAction::ReloadNoCache,
            MenuAction::Stop,
            MenuAction::CopyLink,
            MenuAction::NewWindow,
            MenuAction::WebInspector,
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
            MenuAction::OpenArchivedTabs,
            MenuAction::OpenTaskManager,
            MenuAction::ClearData,
            MenuAction::AddBookmark,
            MenuAction::OpenBookmarks,
            MenuAction::OpenDownloads,
            MenuAction::OpenSettings,
            MenuAction::ZoomIn,
            MenuAction::ZoomOut,
            MenuAction::ZoomReset,
            MenuAction::ToggleSplit,
            MenuAction::SplitResize(10),
            MenuAction::SplitResize(-10),
            MenuAction::SplitResize(0),
            MenuAction::TogglePip,
            MenuAction::ProfileSwitch(0),
            MenuAction::ProfileSwitch(15),
            MenuAction::ProfileNew,
            MenuAction::ProfileManage,
        ] {
            assert_eq!(
                MenuAction::from_menu_id(&MenuId::new(action.id_str())),
                Some(action)
            );
        }
        assert_eq!(MenuAction::from_menu_id(&MenuId::new("unknown")), None);
    }
}
