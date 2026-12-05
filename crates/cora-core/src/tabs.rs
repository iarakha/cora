//! In-memory tab state and history stack for M1 core browsing.

use crate::ipc::{SecurityState, TabId, TabView};

pub const MAX_CLOSED_HISTORY: usize = 50;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClosedTab {
    pub index: usize,
    pub url: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TabRecord {
    pub id: TabId,
    pub url: String,
    pub title: String,
    pub favicon: Option<String>,
    pub loading: bool,
    pub pinned: bool,
    pub unpinned_index: Option<usize>,
    pub can_back: bool,
    pub can_forward: bool,
    pub security: SecurityState,
}

pub fn security_for_url(url: &str, insecure_proceeded: bool) -> SecurityState {
    if insecure_proceeded {
        return SecurityState::Warning;
    }
    if url.starts_with("https://") {
        SecurityState::Secure
    } else if url.starts_with("http://") {
        SecurityState::Warning
    } else {
        SecurityState::Neutral
    }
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
            favicon: self.favicon.clone(),
            loading: self.loading,
            pinned: self.pinned,
        }
    }
}

/// Ordered tab list with active selection and recently-closed stack (FR-TAB-01/02).
#[derive(Debug, Default)]
pub struct TabManager {
    next_id: u64,
    tabs: Vec<TabRecord>,
    active: Option<TabId>,
    closed_tabs: Vec<ClosedTab>,
}

impl TabManager {
    pub fn new() -> Self {
        Self {
            next_id: 1,
            tabs: Vec::new(),
            active: None,
            closed_tabs: Vec::new(),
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

    pub fn has_closed_tabs(&self) -> bool {
        !self.closed_tabs.is_empty()
    }

    /// Create a new tab at the end and make it active.
    pub fn open_tab(&mut self, url: impl Into<String>) -> TabId {
        self.open_tab_at(self.tabs.len(), url)
    }

    pub fn pinned_count(&self) -> usize {
        self.tabs.iter().take_while(|t| t.pinned).count()
    }

    /// Create a new tab at `index` (clamped inside unpinned region) and make it active.
    pub fn open_tab_at(&mut self, index: usize, url: impl Into<String>) -> TabId {
        let id = TabId(self.next_id);
        self.next_id += 1;
        let url = url.into();
        let pos = index.max(self.pinned_count()).min(self.tabs.len());
        self.tabs.insert(
            pos,
            TabRecord {
                id,
                title: url.clone(),
                url: url.clone(),
                favicon: None,
                loading: true,
                pinned: false,
                unpinned_index: None,
                can_back: false,
                can_forward: false,
                security: security_for_url(&url, false),
            },
        );
        self.active = Some(id);
        id
    }

    /// Pin or unpin `id`, maintaining pinned tabs strictly before normal tabs and restoring
    /// previous unpinned list position on unpin (FR-TAB-03). Returns `false` if unknown.
    pub fn set_pinned(&mut self, id: TabId, pinned: bool) -> bool {
        let Some(pos) = self.tabs.iter().position(|t| t.id == id) else {
            return false;
        };
        if self.tabs[pos].pinned == pinned {
            return true;
        }
        let pinned_before = self.pinned_count();
        let mut tab = self.tabs.remove(pos);
        if pinned {
            let normal_idx = pos.saturating_sub(pinned_before);
            tab.pinned = true;
            tab.unpinned_index = Some(normal_idx);
            self.tabs.insert(pinned_before, tab);
        } else {
            let pinned_after = pinned_before.saturating_sub(1);
            let normal_len = self.tabs.len().saturating_sub(pinned_after);
            let offset = tab.unpinned_index.take().unwrap_or(0).min(normal_len);
            tab.pinned = false;
            self.tabs.insert(pinned_after + offset, tab);
        }
        true
    }

    /// Reorder or move `id` between pinned and normal sections at `section_index` (single level).
    pub fn move_tab(&mut self, id: TabId, target_pinned: bool, section_index: usize) -> bool {
        let Some(pos) = self.tabs.iter().position(|t| t.id == id) else {
            return false;
        };
        let pinned_before = self.pinned_count();
        let was_pinned = self.tabs[pos].pinned;
        let mut tab = self.tabs.remove(pos);
        if target_pinned && !was_pinned {
            tab.unpinned_index = Some(pos.saturating_sub(pinned_before));
        } else if !target_pinned {
            tab.unpinned_index = None;
        }
        tab.pinned = target_pinned;
        let pinned_now = self.pinned_count();
        let dest = if target_pinned {
            section_index.min(pinned_now)
        } else {
            let normal_len = self.tabs.len().saturating_sub(pinned_now);
            pinned_now + section_index.min(normal_len)
        };
        self.tabs.insert(dest, tab);
        true
    }

    /// Duplicate `id` adjacent to its source tab (matching pinned state), making the copy active.
    pub fn duplicate_tab(&mut self, id: TabId) -> Option<(TabId, String)> {
        let pos = self.tabs.iter().position(|t| t.id == id)?;
        let src = &self.tabs[pos];
        let url = src.url.clone();
        let pinned = src.pinned;
        let new_id = TabId(self.next_id);
        self.next_id += 1;
        self.tabs.insert(
            pos + 1,
            TabRecord {
                id: new_id,
                title: src.title.clone(),
                url: url.clone(),
                favicon: src.favicon.clone(),
                loading: true,
                pinned,
                unpinned_index: None,
                can_back: false,
                can_forward: false,
                security: security_for_url(&url, false),
            },
        );
        self.active = Some(new_id);
        Some((new_id, url))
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

    /// Close a tab, saving non-blank URLs with original index for reopen, and return new active tab.
    pub fn close_tab(&mut self, id: TabId) -> Option<TabId> {
        let idx = self.tabs.iter().position(|t| t.id == id)?;
        let removed = self.tabs.remove(idx);
        if removed.url != "about:blank" {
            if self.closed_tabs.len() >= MAX_CLOSED_HISTORY {
                self.closed_tabs.remove(0);
            }
            self.closed_tabs.push(ClosedTab {
                index: idx,
                url: removed.url,
            });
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

    /// Pop the most recently closed tab entry (Cmd+Shift+T).
    pub fn pop_closed_tab(&mut self) -> Option<ClosedTab> {
        self.closed_tabs.pop()
    }

    pub fn set_loading(&mut self, id: TabId, loading: bool, url: Option<&str>) {
        if let Some(tab) = self.tabs.iter_mut().find(|t| t.id == id) {
            tab.loading = loading;
            if let Some(url) = url {
                if tab.url != url {
                    tab.favicon = None;
                }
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

    pub fn set_favicon(&mut self, id: TabId, favicon: Option<String>) {
        if let Some(tab) = self.tabs.iter_mut().find(|t| t.id == id) {
            tab.favicon = favicon.filter(|u| !u.trim().is_empty());
        }
    }

    pub fn set_nav_capabilities(&mut self, id: TabId, can_back: bool, can_forward: bool) {
        if let Some(tab) = self.tabs.iter_mut().find(|t| t.id == id) {
            tab.can_back = can_back;
            tab.can_forward = can_forward;
        }
    }

    pub fn set_security(&mut self, id: TabId, security: SecurityState) {
        if let Some(tab) = self.tabs.iter_mut().find(|t| t.id == id) {
            tab.security = security;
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
    fn open_activate_close_and_reopen_tabs_at_original_index() {
        let mut mgr = TabManager::new();
        let t1 = mgr.open_tab("https://one.test/");
        let t2 = mgr.open_tab("https://two.test/");
        let t3 = mgr.open_tab("https://three.test/");
        assert_eq!(mgr.active_id(), Some(t3));

        assert!(mgr.activate(t1));
        assert!(!mgr.activate(TabId(999)));
        assert_eq!(mgr.active_id(), Some(t1));

        assert_eq!(mgr.close_tab(t2), Some(t1));
        let closed = mgr.pop_closed_tab().unwrap();
        assert_eq!(
            closed,
            ClosedTab {
                index: 1,
                url: "https://two.test/".into()
            }
        );
        let reopened = mgr.open_tab_at(closed.index, closed.url);
        let (views, active) = mgr.snapshot();
        assert_eq!(active, Some(reopened));
        assert_eq!(views.len(), 3);
        assert_eq!(views[1].id, reopened);
        assert_eq!(views[1].url, "https://two.test/");

        assert_eq!(mgr.close_tab(t1), Some(reopened));
        assert_eq!(mgr.close_tab(reopened), Some(t3));
        assert_eq!(mgr.close_tab(t3), None);
    }

    #[test]
    fn closed_tabs_stack_bounded_to_50() {
        let mut mgr = TabManager::new();
        for i in 0..60 {
            let id = mgr.open_tab(format!("https://tab-{i}.test/"));
            mgr.close_tab(id);
        }
        let mut popped = Vec::new();
        while let Some(c) = mgr.pop_closed_tab() {
            popped.push(c.url);
        }
        assert_eq!(popped.len(), MAX_CLOSED_HISTORY);
        assert_eq!(
            popped.first().map(String::as_str),
            Some("https://tab-59.test/")
        );
        assert_eq!(
            popped.last().map(String::as_str),
            Some("https://tab-10.test/")
        );
    }

    #[test]
    fn pin_and_unpin_restores_previous_normal_index() {
        let mut mgr = TabManager::new();
        let t1 = mgr.open_tab("https://one.test/");
        let t2 = mgr.open_tab("https://two.test/");
        let t3 = mgr.open_tab("https://three.test/");

        assert!(mgr.set_pinned(t2, true));
        let (views, _) = mgr.snapshot();
        let ids: Vec<(TabId, bool)> = views.iter().map(|v| (v.id, v.pinned)).collect();
        assert_eq!(ids, vec![(t2, true), (t1, false), (t3, false)]);

        // Unpinning returns t2 between t1 and t3 (its original normal-list index 1).
        assert!(mgr.set_pinned(t2, false));
        let (views, _) = mgr.snapshot();
        let ids: Vec<(TabId, bool)> = views.iter().map(|v| (v.id, v.pinned)).collect();
        assert_eq!(ids, vec![(t1, false), (t2, false), (t3, false)]);
    }

    #[test]
    fn pinned_tabs_stay_single_level_and_reorder() {
        let mut mgr = TabManager::new();
        let t1 = mgr.open_tab("https://one.test/");
        let t2 = mgr.open_tab("https://two.test/");
        let t3 = mgr.open_tab("https://three.test/");
        let t4 = mgr.open_tab("https://four.test/");

        assert!(mgr.set_pinned(t1, true));
        assert!(mgr.set_pinned(t2, true));
        assert!(mgr.set_pinned(t3, true));
        // Dragging t1 to pinned slot 2 reorders cleanly without nesting.
        assert!(mgr.move_tab(t1, true, 2));
        // Dragging normal t4 into pinned slot 1 pins it at slot 1.
        assert!(mgr.move_tab(t4, true, 1));
        let (views, _) = mgr.snapshot();
        let ids: Vec<(TabId, bool)> = views.iter().map(|v| (v.id, v.pinned)).collect();
        assert_eq!(ids, vec![(t2, true), (t4, true), (t3, true), (t1, true)]);
        // Dragging pinned t4 back to normal slot 0 unpins at requested position.
        assert!(mgr.move_tab(t4, false, 0));
        let (views, _) = mgr.snapshot();
        assert_eq!(views[3].id, t4);
        assert!(!views[3].pinned);

        // Opening an unpinned tab never places it before pinned tabs even with index 0.
        let t5 = mgr.open_tab_at(0, "https://five.test/");
        let (views, _) = mgr.snapshot();
        assert_eq!(views.iter().take_while(|v| v.pinned).count(), 3);
        assert_eq!(views[3].id, t5);
        assert!(!views[3].pinned);
    }

    #[test]
    fn duplicate_tab_preserves_pinned_state_and_activates_copy() {
        let mut mgr = TabManager::new();
        let t1 = mgr.open_tab("https://one.test/");
        let _t2 = mgr.open_tab("https://two.test/");
        assert!(mgr.set_pinned(t1, true));

        let (dup_id, dup_url) = mgr.duplicate_tab(t1).unwrap();
        assert_eq!(dup_url, "https://one.test/");
        assert_eq!(mgr.active_id(), Some(dup_id));
        let (views, _) = mgr.snapshot();
        assert_eq!(views[0].id, t1);
        assert_eq!(views[1].id, dup_id);
        assert!(views[1].pinned);
        assert!(!views[2].pinned);
    }
}
