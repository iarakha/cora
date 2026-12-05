//! In-memory tab state and history stack for M1 core browsing.

use crate::ipc::{TabId, TabView};

const MAX_CLOSED_HISTORY: usize = 32;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TabRecord {
    pub id: TabId,
    pub url: String,
    pub title: String,
    pub loading: bool,
    pub can_back: bool,
    pub can_forward: bool,
}

impl TabRecord {
    fn view(&self) -> TabView {
        TabView {
            id: self.id,
            title: if self.title.is_empty() {
                self.url.clone()
            } else {
                self.title.clone()
            },
            url: self.url.clone(),
            loading: self.loading,
        }
    }
}

/// Ordered tab list with active selection and recently-closed stack (FR-TAB-01/02).
#[derive(Debug, Default)]
pub struct TabManager {
    next_id: u64,
    tabs: Vec<TabRecord>,
    active: Option<TabId>,
    closed_urls: Vec<String>,
}

impl TabManager {
    pub fn new() -> Self {
        Self {
            next_id: 1,
            tabs: Vec::new(),
            active: None,
            closed_urls: Vec::new(),
        }
    }

    pub fn active_id(&self) -> Option<TabId> {
        self.active
    }

    pub fn get(&self, id: TabId) -> Option<&TabRecord> {
        self.tabs.iter().find(|t| t.id == id)
    }

    pub fn active(&self) -> Option<&TabRecord> {
        self.active.and_then(|id| self.get(id))
    }

    /// Create a new tab and make it active.
    pub fn open_tab(&mut self, url: impl Into<String>) -> TabId {
        let id = TabId(self.next_id);
        self.next_id += 1;
        let url = url.into();
        self.tabs.push(TabRecord {
            id,
            title: url.clone(),
            url,
            loading: true,
            can_back: false,
            can_forward: false,
        });
        self.active = Some(id);
        id
    }

    /// Activate an existing tab; returns false if unknown.
    pub fn activate(&mut self, id: TabId) -> bool {
        if self.tabs.iter().any(|t| t.id == id) {
            self.active = Some(id);
            true
        } else {
            false
        }
    }

    /// Close a tab, saving non-blank URLs for reopen, and return the newly active tab if any.
    pub fn close_tab(&mut self, id: TabId) -> Option<TabId> {
        let idx = self.tabs.iter().position(|t| t.id == id)?;
        let removed = self.tabs.remove(idx);
        if removed.url != "about:blank" {
            if self.closed_urls.len() >= MAX_CLOSED_HISTORY {
                self.closed_urls.remove(0);
            }
            self.closed_urls.push(removed.url);
        }
        if self.active == Some(id) {
            self.active = if self.tabs.is_empty() {
                None
            } else {
                let next_idx = idx.min(self.tabs.len() - 1);
                Some(self.tabs[next_idx].id)
            };
        }
        self.active
    }

    /// Pop the most recently closed URL (Cmd+Shift+T).
    pub fn pop_closed_url(&mut self) -> Option<String> {
        self.closed_urls.pop()
    }

    pub fn set_loading(&mut self, id: TabId, loading: bool, url: Option<&str>) {
        if let Some(tab) = self.tabs.iter_mut().find(|t| t.id == id) {
            tab.loading = loading;
            if let Some(url) = url {
                tab.url = url.to_owned();
                if tab.title.is_empty() {
                    tab.title = url.to_owned();
                }
            }
        }
    }

    pub fn set_title(&mut self, id: TabId, title: &str) {
        if let Some(tab) = self.tabs.iter_mut().find(|t| t.id == id) {
            tab.title = if title.trim().is_empty() {
                tab.url.clone()
            } else {
                title.to_owned()
            };
        }
    }

    pub fn set_nav_capabilities(&mut self, id: TabId, can_back: bool, can_forward: bool) {
        if let Some(tab) = self.tabs.iter_mut().find(|t| t.id == id) {
            tab.can_back = can_back;
            tab.can_forward = can_forward;
        }
    }

    pub fn snapshot(&self) -> (Vec<TabView>, Option<TabId>) {
        (self.tabs.iter().map(TabRecord::view).collect(), self.active)
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;

    #[test]
    fn open_activate_close_and_reopen_tabs() {
        let mut mgr = TabManager::new();
        let t1 = mgr.open_tab("https://example.com/");
        let t2 = mgr.open_tab("https://rust-lang.org/");
        assert_eq!(mgr.active_id(), Some(t2));

        assert!(mgr.activate(t1));
        assert!(!mgr.activate(TabId(999)));
        assert_eq!(mgr.active_id(), Some(t1));

        let next = mgr.close_tab(t1);
        assert_eq!(next, Some(t2));
        assert_eq!(
            mgr.pop_closed_url().as_deref(),
            Some("https://example.com/")
        );
        assert_eq!(mgr.pop_closed_url(), None);

        assert_eq!(mgr.close_tab(t2), None);
        assert_eq!(mgr.snapshot().0.len(), 0);
    }
}
