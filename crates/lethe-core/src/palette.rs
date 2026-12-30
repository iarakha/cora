//! Command palette ranking & inline URL autocomplete (FR-CMD-01..04, FR-NAV-05).

use crate::{
    Target,
    ipc::{TabId, TabView},
    resolve_input,
};
use serde::{Deserialize, Serialize};

pub const MAX_HISTORY_ENTRIES: usize = 500;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HistoryEntry {
    pub url: String,
    pub title: String,
    pub visits: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BookmarkEntry {
    pub url: String,
    pub title: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum PaletteAction {
    Navigate { input: String },
    ActivateTab { tab: TabId },
    OpenUrl { url: String, new_tab: bool },
    RunCommand { id: String },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PaletteItem {
    pub title: String,
    pub subtitle: String,
    pub shortcut: Option<String>,
    pub action: PaletteAction,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PaletteGroup {
    pub label: String,
    pub items: Vec<PaletteItem>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AutocompleteMatch {
    pub prefix: String,
    pub suffix: String,
    pub full_url: String,
}

struct BuiltinCmd {
    id: &'static str,
    title: &'static str,
    keywords: &'static str,
    shortcut: &'static str,
}

const COMMANDS: &[BuiltinCmd] = &[
    BuiltinCmd {
        id: "toggle_sidebar",
        title: "Toggle sidebar",
        keywords: "sidebar collapse expand peek",
        shortcut: "⌘S",
    },
    BuiltinCmd {
        id: "new_tab",
        title: "New tab",
        keywords: "new tab create",
        shortcut: "⌘T",
    },
    BuiltinCmd {
        id: "close_tab",
        title: "Close tab",
        keywords: "close current tab",
        shortcut: "⌘W",
    },
    BuiltinCmd {
        id: "reload",
        title: "Reload page",
        keywords: "refresh reload",
        shortcut: "⌘R",
    },
    BuiltinCmd {
        id: "find",
        title: "Find in page",
        keywords: "search find text",
        shortcut: "⌘F",
    },
    BuiltinCmd {
        id: "tab_overview",
        title: "Show all tabs (Tab overview)",
        keywords: "overview grid tabs switcher",
        shortcut: "⌘⇧A",
    },
    BuiltinCmd {
        id: "copy_url",
        title: "Copy current link",
        keywords: "copy link url clipboard",
        shortcut: "",
    },
    BuiltinCmd {
        id: "nav_back",
        title: "Back",
        keywords: "history back previous",
        shortcut: "⌘[",
    },
    BuiltinCmd {
        id: "nav_forward",
        title: "Forward",
        keywords: "history forward next",
        shortcut: "⌘]",
    },
    BuiltinCmd {
        id: "open_settings",
        title: "Open Settings",
        keywords: "preferences settings",
        shortcut: "⌘,",
    },
    BuiltinCmd {
        id: "clear_data",
        title: "Clear browsing data",
        keywords: "clear history cookies cache data",
        shortcut: "⌘⇧⌫",
    },
    BuiltinCmd {
        id: "new_private_window",
        title: "New private window",
        keywords: "incognito private window",
        shortcut: "⌘⇧N",
    },
    BuiltinCmd {
        id: "open_history",
        title: "Open History",
        keywords: "history visited pages recent",
        shortcut: "⌘Y",
    },
    BuiltinCmd {
        id: "open_archived_tabs",
        title: "Open Archived Tabs",
        keywords: "archive archived inactive old tabs restore",
        shortcut: "⇧⌘E",
    },
    BuiltinCmd {
        id: "open_bookmarks",
        title: "Open Bookmarks",
        keywords: "bookmarks saved folders",
        shortcut: "⌥⌘B",
    },
    BuiltinCmd {
        id: "add_bookmark",
        title: "Bookmark this page",
        keywords: "bookmark save star",
        shortcut: "⌘D",
    },
    BuiltinCmd {
        id: "open_downloads",
        title: "Open Downloads",
        keywords: "downloads files",
        shortcut: "⌘⇧J",
    },
    BuiltinCmd {
        id: "toggle_split",
        title: "Toggle Split View",
        keywords: "split view side by side",
        shortcut: "⌥⌘S",
    },
    BuiltinCmd {
        id: "toggle_pip",
        title: "Toggle Picture-in-Picture",
        keywords: "pip video floating",
        shortcut: "⌥⌘P",
    },
];

/// In-memory session index for visited URLs and bookmarks backing `FR-CMD-02` & `FR-NAV-05`.
#[derive(Debug, Default)]
pub struct SessionIndex {
    history: Vec<HistoryEntry>,
    bookmarks: Vec<BookmarkEntry>,
}

impl SessionIndex {
    pub fn new() -> Self {
        Self {
            history: Vec::new(),
            bookmarks: Vec::new(),
        }
    }

    pub fn record_visit(&mut self, url: &str, title: &str) {
        if url.is_empty() || url == "about:blank" || url.starts_with("lethe://") {
            return;
        }
        if let Some(pos) = self.history.iter().position(|h| h.url == url) {
            let mut entry = self.history.remove(pos);
            entry.visits = entry.visits.saturating_add(1);
            if !title.trim().is_empty() && title != url {
                entry.title = title.to_owned();
            }
            self.history.insert(0, entry);
        } else {
            self.history.insert(
                0,
                HistoryEntry {
                    url: url.to_owned(),
                    title: if title.trim().is_empty() {
                        url.to_owned()
                    } else {
                        title.to_owned()
                    },
                    visits: 1,
                },
            );
            if self.history.len() > MAX_HISTORY_ENTRIES {
                self.history.truncate(MAX_HISTORY_ENTRIES);
            }
        }
    }

    pub fn add_bookmark(&mut self, url: impl Into<String>, title: impl Into<String>) {
        let url = url.into();
        let title = title.into();
        if let Some(existing) = self.bookmarks.iter_mut().find(|b| b.url == url) {
            existing.title = title;
        } else {
            self.bookmarks.push(BookmarkEntry { url, title });
        }
    }

    pub fn clear_history(&mut self) {
        self.history.clear();
    }

    pub fn replace_history(&mut self, items: Vec<HistoryEntry>) {
        self.history = items;
        self.history.truncate(MAX_HISTORY_ENTRIES);
    }

    pub fn replace_bookmarks(&mut self, items: Vec<BookmarkEntry>) {
        self.bookmarks = items;
    }

    pub fn remove_bookmark(&mut self, url: &str) {
        self.bookmarks.retain(|b| b.url != url.trim());
    }

    pub fn history(&self) -> &[HistoryEntry] {
        &self.history
    }

    pub fn bookmarks(&self) -> &[BookmarkEntry] {
        &self.bookmarks
    }
}

fn score_match(needle: &str, title: &str, url: &str) -> Option<u8> {
    if needle.is_empty() {
        return Some(1);
    }
    let t = title.to_ascii_lowercase();
    let u = url.to_ascii_lowercase();
    if t.starts_with(needle) || u.starts_with(needle) {
        Some(3)
    } else if t.contains(needle) || u.contains(needle) {
        Some(2)
    } else {
        None
    }
}

fn top_matches<T>(
    items: impl IntoIterator<Item = T>,
    limit: usize,
    mut build: impl FnMut(T) -> Option<(u8, PaletteItem)>,
) -> Vec<PaletteItem> {
    let mut ranked: Vec<(u8, PaletteItem)> = items.into_iter().filter_map(&mut build).collect();
    ranked.sort_by_key(|entry| std::cmp::Reverse(entry.0));
    ranked.truncate(limit);
    ranked.into_iter().map(|(_, item)| item).collect()
}

/// Rank command palette groups strictly in PRD order:
/// `Search`, `Open tabs`, `History`, `Bookmarks`, `Commands` (`FR-CMD-02`).
pub fn query_palette(
    raw_query: &str,
    tabs: &[TabView],
    history: &[HistoryEntry],
    bookmarks: &[BookmarkEntry],
) -> Vec<PaletteGroup> {
    let q = raw_query.trim();
    let needle = q.to_ascii_lowercase();
    let mut groups = Vec::new();

    if !q.is_empty() {
        // Only show an address when the input is one: a search goes to the chosen engine.
        let page = crate::ipc::internal_page_panel(q).is_some();
        let subtitle = match resolve_input(q) {
            Some(Target::Url(url)) => url,
            _ if page => "Lethe page".to_owned(),
            _ => "Search with your default engine".to_owned(),
        };
        groups.push(PaletteGroup {
            label: "Search".into(),
            items: vec![PaletteItem {
                title: if page {
                    format!("Open {q}")
                } else {
                    format!("Search \"{q}\"")
                },
                subtitle,
                shortcut: Some("↵".into()),
                action: PaletteAction::Navigate {
                    input: q.to_owned(),
                },
            }],
        });
    }

    let tab_items = top_matches(tabs, 5, |t| {
        Some((
            score_match(&needle, &t.title, &t.url)?,
            PaletteItem {
                title: t.title.clone(),
                subtitle: t.url.clone(),
                shortcut: Some("Switch to tab".into()),
                action: PaletteAction::ActivateTab { tab: t.id },
            },
        ))
    });
    if !tab_items.is_empty() {
        groups.push(PaletteGroup {
            label: "Open tabs".into(),
            items: tab_items,
        });
    }

    let hist_items = top_matches(history, 5, |h| {
        Some((
            score_match(&needle, &h.title, &h.url)?,
            PaletteItem {
                title: h.title.clone(),
                subtitle: h.url.clone(),
                shortcut: None,
                action: PaletteAction::OpenUrl {
                    url: h.url.clone(),
                    new_tab: false,
                },
            },
        ))
    });
    if !hist_items.is_empty() {
        groups.push(PaletteGroup {
            label: "History".into(),
            items: hist_items,
        });
    }

    let bkm_items = top_matches(bookmarks, 5, |b| {
        Some((
            score_match(&needle, &b.title, &b.url)?,
            PaletteItem {
                title: b.title.clone(),
                subtitle: b.url.clone(),
                shortcut: None,
                action: PaletteAction::OpenUrl {
                    url: b.url.clone(),
                    new_tab: false,
                },
            },
        ))
    });
    if !bkm_items.is_empty() {
        groups.push(PaletteGroup {
            label: "Bookmarks".into(),
            items: bkm_items,
        });
    }

    let cmd_items = top_matches(COMMANDS, 6, |c| {
        let s = if needle.is_empty() {
            1
        } else {
            score_match(&needle, c.title, c.keywords)?
        };
        Some((
            s,
            PaletteItem {
                title: c.title.into(),
                subtitle: "Command".into(),
                shortcut: (!c.shortcut.is_empty()).then(|| c.shortcut.into()),
                action: PaletteAction::RunCommand { id: c.id.into() },
            },
        ))
    });
    if !cmd_items.is_empty() {
        groups.push(PaletteGroup {
            label: "Commands".into(),
            items: cmd_items,
        });
    }

    groups
}

/// Inline URL prefix autocomplete from open tabs, history, and bookmarks (`FR-NAV-05`).
pub fn autocomplete_prefix(
    raw_prefix: &str,
    tabs: &[TabView],
    history: &[HistoryEntry],
    bookmarks: &[BookmarkEntry],
) -> Option<AutocompleteMatch> {
    let prefix = raw_prefix.trim_start();
    if prefix.len() < 2 {
        return None;
    }
    let lower = prefix.to_ascii_lowercase();
    let has_scheme = lower.starts_with("http://") || lower.starts_with("https://");

    let candidates = tabs
        .iter()
        .map(|t| t.url.as_str())
        .chain(history.iter().map(|h| h.url.as_str()))
        .chain(bookmarks.iter().map(|b| b.url.as_str()));

    for url in candidates {
        if url == "about:blank" || url.starts_with("lethe://") {
            continue;
        }
        let url_lower = url.to_ascii_lowercase();
        if has_scheme {
            if url_lower.starts_with(&lower) && url.len() > prefix.len() {
                return Some(AutocompleteMatch {
                    prefix: prefix.to_owned(),
                    suffix: url[prefix.len()..].to_owned(),
                    full_url: url.to_owned(),
                });
            }
            continue;
        }
        let stripped = url
            .strip_prefix("https://")
            .or_else(|| url.strip_prefix("http://"))
            .unwrap_or(url);
        let stripped_no_www = stripped.strip_prefix("www.").unwrap_or(stripped);
        for hay in [stripped, stripped_no_www] {
            if hay.to_ascii_lowercase().starts_with(&lower) && hay.len() > prefix.len() {
                return Some(AutocompleteMatch {
                    prefix: prefix.to_owned(),
                    suffix: hay[prefix.len()..].to_owned(),
                    full_url: url.to_owned(),
                });
            }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;

    fn tab(id: u64, title: &str, url: &str) -> TabView {
        TabView {
            id: TabId(id),
            title: title.into(),
            url: url.into(),
            favicon: None,
            loading: false,
            pinned: false,
            audio_playing: false,
            muted: false,
            unread: false,
            discarded: false,
        }
    }

    #[test]
    fn groups_appear_in_fixed_order_and_no_match_shows_only_search() {
        let tabs = vec![tab(1, "Example Tab", "https://example.com/")];
        let mut idx = SessionIndex::new();
        idx.record_visit("https://example.com/docs", "Example Docs");
        idx.add_bookmark("https://example.com/guide", "Example Guide");

        let groups = query_palette("ex", &tabs, idx.history(), idx.bookmarks());
        let labels: Vec<&str> = groups.iter().map(|g| g.label.as_str()).collect();
        assert_eq!(
            labels,
            vec!["Search", "Open tabs", "History", "Bookmarks", "Commands"]
        );

        let cmd_groups = query_palette("toggle sidebar", &tabs, idx.history(), idx.bookmarks());
        assert_eq!(
            cmd_groups
                .iter()
                .map(|g| g.label.as_str())
                .collect::<Vec<_>>(),
            vec!["Search", "Commands"]
        );

        let none = query_palette("zzqqxx", &tabs, idx.history(), idx.bookmarks());
        assert_eq!(
            none.iter().map(|g| g.label.as_str()).collect::<Vec<_>>(),
            vec!["Search"]
        );
    }

    #[test]
    fn inline_autocomplete_matches_scheme_or_host_prefix() {
        let mut idx = SessionIndex::new();
        idx.record_visit("https://127.0.0.1:8444/ok", "OK");
        let hit =
            autocomplete_prefix("127.0.0.1:8444/o", &[], idx.history(), idx.bookmarks()).unwrap();
        assert_eq!(hit.suffix, "k");
        assert_eq!(hit.full_url, "https://127.0.0.1:8444/ok");

        let exact_scheme = autocomplete_prefix(
            "https://127.0.0.1:8444/o",
            &[],
            idx.history(),
            idx.bookmarks(),
        )
        .unwrap();
        assert_eq!(exact_scheme.suffix, "k");
    }

    #[test]
    fn lethe_address_is_opened_not_searched() {
        let groups = query_palette("lethe://tasks", &[], &[], &[]);
        assert_eq!(groups[0].items[0].title, "Open lethe://tasks");
        assert_eq!(groups[0].items[0].subtitle, "Lethe page");
    }
}
