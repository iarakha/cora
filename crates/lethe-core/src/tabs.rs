//! In-memory tab state and history stack for M1 core browsing.

use crate::ipc::{SecurityState, TabId, TabView};
use std::sync::{
    Arc,
    atomic::{AtomicU64, Ordering},
};

pub const MAX_CLOSED_HISTORY: usize = 50;

/// Closing at least this many tabs at once asks for confirmation first (FR-TAB-17).
pub const CONFIRM_CLOSE_MIN_TABS: usize = 3;

/// True when closing `count` tabs should show the confirmation dialog.
pub fn needs_close_confirm(enabled: bool, confirmed: bool, count: usize) -> bool {
    enabled && !confirmed && count >= CONFIRM_CLOSE_MIN_TABS
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClosedTab {
    pub index: usize,
    pub url: String,
}

/// Largest icon kept with the session, as a `data:` URL.
pub const MAX_SAVED_ICON: usize = 12_000;

/// Scheme and host of an address; an address without a host is a site of its own.
fn site_of(url: &str) -> &str {
    url.find("://")
        .map(|at| at + 3)
        .and_then(|start| {
            let end = url[start..].find(['/', '?', '#']).map(|n| start + n);
            let site = &url[..end.unwrap_or(url.len())];
            (site.len() > start).then_some(site)
        })
        .unwrap_or(url)
}

fn is_saved_icon(icon: &str) -> bool {
    icon.starts_with("data:image/") && icon.len() <= MAX_SAVED_ICON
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
    pub audio_playing: bool,
    pub muted: bool,
    pub unread: bool,
    pub can_back: bool,
    pub can_forward: bool,
    pub security: SecurityState,
    pub discarded: bool,
    /// Epoch ms the tab was last seen in use (FR-TAB-16); 0 = unknown.
    pub last_active_ms: i64,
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
            audio_playing: self.audio_playing,
            muted: self.muted,
            unread: self.unread,
            discarded: self.discarded,
        }
    }
}

/// Ordered tab list with active selection and recently-closed stack (FR-TAB-01..07).
#[derive(Debug)]
pub struct TabManager {
    seq: Arc<AtomicU64>,
    tabs: Vec<TabRecord>,
    active: Option<TabId>,
    closed_tabs: Vec<ClosedTab>,
    close_selects_previous: bool,
}

impl Default for TabManager {
    fn default() -> Self {
        Self::new()
    }
}

impl TabManager {
    pub fn new() -> Self {
        Self::with_shared_seq(Arc::new(AtomicU64::new(1)))
    }

    pub fn with_shared_seq(seq: Arc<AtomicU64>) -> Self {
        Self {
            seq,
            tabs: Vec::new(),
            active: None,
            closed_tabs: Vec::new(),
            close_selects_previous: false,
        }
    }

    fn alloc_id(&self) -> TabId {
        TabId(self.seq.fetch_add(1, Ordering::Relaxed))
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

    pub fn set_discarded(&mut self, id: TabId, discarded: bool) {
        if let Some(t) = self.tabs.iter_mut().find(|t| t.id == id) {
            t.discarded = discarded;
            if discarded {
                t.loading = false;
                t.audio_playing = false;
            }
        }
    }

    pub fn restore_tabs(
        &mut self,
        items: impl IntoIterator<Item = (String, String, bool, bool)>,
    ) -> (Vec<TabId>, Option<TabId>) {
        self.tabs.clear();
        self.active = None;
        let mut ids = Vec::new();
        let mut active_id = None;
        for (url, title, pinned, is_active) in items {
            let id = self.alloc_id();
            let sec = security_for_url(&url, false);
            self.tabs.push(TabRecord {
                id,
                url,
                title,
                favicon: None,
                loading: false,
                pinned,
                unpinned_index: None,
                audio_playing: false,
                muted: false,
                unread: false,
                can_back: false,
                can_forward: false,
                security: sec,
                discarded: !is_active,
                last_active_ms: crate::archive::now_ms(),
            });
            ids.push(id);
            if is_active {
                active_id = Some(id);
            }
        }
        let chosen = active_id.or_else(|| ids.first().copied());
        if let Some(act) = chosen {
            self.activate(act);
        }
        (ids, chosen)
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
        let id = self.alloc_id();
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
                audio_playing: false,
                muted: false,
                unread: false,
                can_back: false,
                can_forward: false,
                security: security_for_url(&url, false),
                discarded: false,
                last_active_ms: crate::archive::now_ms(),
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
        let new_id = self.alloc_id();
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
                audio_playing: false,
                muted: false,
                unread: false,
                can_back: false,
                can_forward: false,
                security: security_for_url(&url, false),
                discarded: false,
                last_active_ms: crate::archive::now_ms(),
            },
        );
        self.active = Some(new_id);
        Some((new_id, url))
    }

    /// Record that the active tab is in use now; the periodic scan and every session save call this.
    pub fn stamp_active(&mut self, now_ms: i64) {
        if let Some(id) = self.active
            && let Some(t) = self.tabs.iter_mut().find(|t| t.id == id)
        {
            t.last_active_ms = now_ms;
        }
    }

    /// Restore a saved last-used clock after a session restore.
    pub fn set_last_active(&mut self, id: TabId, ms: i64) {
        if let Some(t) = self.tabs.iter_mut().find(|t| t.id == id) {
            t.last_active_ms = ms;
        }
    }

    pub fn last_active_ms(&self, id: TabId) -> i64 {
        self.get(id).map_or(0, |t| t.last_active_ms)
    }

    /// Candidates for the archive policy: every tab with its pin state and use flags.
    pub fn archive_candidates(
        &self,
        also_in_use: &[TabId],
    ) -> Vec<crate::archive::ArchiveCandidate> {
        self.tabs
            .iter()
            .map(|t| crate::archive::ArchiveCandidate {
                id: t.id,
                pinned: t.pinned,
                in_use: self.active == Some(t.id) || t.audio_playing || also_in_use.contains(&t.id),
                last_active_ms: t.last_active_ms,
            })
            .collect()
    }

    pub fn is_empty(&self) -> bool {
        self.tabs.is_empty()
    }

    pub fn set_audio_playing(&mut self, id: TabId, playing: bool) -> bool {
        if let Some(tab) = self.tabs.iter_mut().find(|t| t.id == id)
            && tab.audio_playing != playing
        {
            tab.audio_playing = playing;
            return true;
        }
        false
    }

    pub fn toggle_mute(&mut self, id: TabId) -> Option<bool> {
        let tab = self.tabs.iter_mut().find(|t| t.id == id)?;
        tab.muted = !tab.muted;
        Some(tab.muted)
    }

    /// How many tabs `close_others(keep)` would close.
    pub fn others_count(&self, keep: TabId) -> usize {
        let Some(target) = self.tabs.iter().find(|t| t.id == keep) else {
            return 0;
        };
        self.tabs
            .iter()
            .filter(|t| t.id != keep && t.pinned == target.pinned)
            .count()
    }

    /// How many tabs `close_below(tab)` would close.
    pub fn below_count(&self, tab: TabId) -> usize {
        let Some(pos) = self.tabs.iter().position(|t| t.id == tab) else {
            return 0;
        };
        let pinned = self.tabs[pos].pinned;
        self.tabs[pos + 1..]
            .iter()
            .take_while(|t| t.pinned == pinned)
            .count()
    }

    /// Close all other tabs in the same section (or all unpinned tabs except `keep`).
    pub fn close_others(&mut self, keep: TabId) -> Vec<TabId> {
        let Some(target) = self.tabs.iter().find(|t| t.id == keep) else {
            return Vec::new();
        };
        let target_pinned = target.pinned;
        let to_close: Vec<TabId> = self
            .tabs
            .iter()
            .filter(|t| t.id != keep && t.pinned == target_pinned)
            .map(|t| t.id)
            .collect();
        for id in &to_close {
            self.close_tab(*id);
        }
        self.active = Some(keep);
        to_close
    }

    /// Close all tabs below `tab` in its section (pinned or normal).
    pub fn close_below(&mut self, tab: TabId) -> Vec<TabId> {
        let Some(pos) = self.tabs.iter().position(|t| t.id == tab) else {
            return Vec::new();
        };
        let pinned = self.tabs[pos].pinned;
        let to_close: Vec<TabId> = self.tabs[pos + 1..]
            .iter()
            .take_while(|t| t.pinned == pinned)
            .map(|t| t.id)
            .collect();
        for id in &to_close {
            self.close_tab(*id);
        }
        to_close
    }

    /// Detach a tab record from this window for moving into a new window (`FR-TAB-05`).
    pub fn detach_for_window(&mut self, id: TabId) -> Option<(TabRecord, Option<TabId>)> {
        let idx = self.tabs.iter().position(|t| t.id == id)?;
        let mut removed = self.tabs.remove(idx);
        removed.pinned = false;
        removed.unpinned_index = None;
        removed.unread = false;
        if self.active == Some(id) {
            self.active = if self.tabs.is_empty() {
                None
            } else {
                Some(self.tabs[idx.min(self.tabs.len() - 1)].id)
            };
        }
        Some((removed, self.active))
    }

    /// Insert a detached tab record from another window and make it active.
    pub fn adopt_record(&mut self, record: TabRecord) -> TabId {
        let id = record.id;
        self.tabs.push(record);
        self.active = Some(id);
        id
    }

    /// Jump to 1..=8 by 1-based index, or 9 = last tab (`FR-TAB-07`). Out-of-range returns `None`.
    pub fn jump_to(&mut self, slot: usize) -> Option<TabId> {
        let idx = match slot {
            1..=8 => slot - 1,
            9 if !self.tabs.is_empty() => self.tabs.len() - 1,
            _ => return None,
        };
        let target = self.tabs.get(idx)?.id;
        self.activate(target);
        Some(target)
    }

    /// Cycle relative tab (`-1` prev / `+1` next) with wrap-around (`FR-TAB-07`).
    pub fn step_relative(&mut self, delta: isize) -> Option<TabId> {
        let len = self.tabs.len() as isize;
        if len == 0 {
            return None;
        }
        let cur = self
            .active
            .and_then(|a| self.tabs.iter().position(|t| t.id == a))
            .unwrap_or(0) as isize;
        let next = (cur + delta).rem_euclid(len) as usize;
        let target = self.tabs[next].id;
        self.activate(target);
        Some(target)
    }

    /// Activate an existing tab and clear any pinned unread indicator; returns false if unknown.
    pub fn activate(&mut self, id: TabId) -> bool {
        if let Some(tab) = self.tabs.iter_mut().find(|t| t.id == id) {
            tab.unread = false;
            self.active = Some(id);
            true
        } else {
            false
        }
    }

    /// Close a tab, saving non-blank URLs with original index for reopen, and return new active tab.
    /// Choose which tab is selected when the active one closes (FR-SET-05): the one above it
    /// instead of the one below it.
    pub fn set_close_selects_previous(&mut self, previous: bool) {
        self.close_selects_previous = previous;
    }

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
                let next_idx = if self.close_selects_previous {
                    idx.saturating_sub(1)
                } else {
                    idx.min(self.tabs.len() - 1)
                };
                let next = &self.tabs[next_idx];
                if next.pinned && next.discarded {
                    // Closing a tab does not load a pin the person closed; `None` opens a new tab.
                    self.last_used_unpinned()
                } else {
                    Some(next.id)
                }
            };
        }
        self.active
    }

    /// The unpinned tab used most recently: where to go when the pin on screen is closed.
    pub fn last_used_unpinned(&self) -> Option<TabId> {
        self.tabs
            .iter()
            .filter(|t| !t.pinned)
            .max_by_key(|t| t.last_active_ms)
            .map(|t| t.id)
    }

    /// The first tab showing exactly `url`.
    pub fn find_by_url(&self, url: &str) -> Option<TabId> {
        self.tabs.iter().find(|t| t.url == url).map(|t| t.id)
    }

    /// Pop the most recently closed tab entry (Cmd+Shift+T).
    pub fn pop_closed_tab(&mut self) -> Option<ClosedTab> {
        self.closed_tabs.pop()
    }

    pub fn set_loading(&mut self, id: TabId, loading: bool, url: Option<&str>) {
        let is_active = self.active == Some(id);
        if let Some(tab) = self.tabs.iter_mut().find(|t| t.id == id) {
            let finished_load = tab.loading && !loading;
            tab.loading = loading;
            if let Some(url) = url {
                // The icon stays within a site, so it does not blink off between its pages.
                if site_of(&tab.url) != site_of(url) {
                    tab.favicon = None;
                }
                tab.url = url.to_owned();
                if tab.title.is_empty() {
                    tab.title = url.to_owned();
                }
            }
            if tab.pinned && !is_active && finished_load {
                tab.unread = true;
            }
        }
    }

    pub fn set_title(&mut self, id: TabId, title: &str) {
        let is_active = self.active == Some(id);
        if let Some(tab) = self.tabs.iter_mut().find(|t| t.id == id) {
            let next = if title.trim().is_empty() {
                tab.url.clone()
            } else {
                title.to_owned()
            };
            if tab.pinned && !is_active && tab.title != next {
                tab.unread = true;
            }
            tab.title = next;
        }
    }

    /// What to keep of each tab's icon with the session, in tab order: only a picture held
    /// locally, so that opening Lethe again asks no site for anything.
    pub fn saved_icons(&self) -> Vec<Option<String>> {
        self.tabs
            .iter()
            .map(|t| t.favicon.clone().filter(|f| is_saved_icon(f)))
            .collect()
    }

    /// Put back an icon read from the session.
    pub fn restore_icon(&mut self, id: TabId, icon: String) {
        if is_saved_icon(&icon) {
            self.set_favicon(id, Some(icon));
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

/// Whether following `target` from `current` goes to another web site (`www.` is ignored).
pub fn leaves_site(current: &str, target: &str) -> bool {
    fn site(url: &str) -> Option<(String, Option<u16>)> {
        let parsed = url::Url::parse(url).ok()?;
        if !matches!(parsed.scheme(), "http" | "https") {
            return None;
        }
        let host = parsed.host_str()?;
        Some((
            host.strip_prefix("www.").unwrap_or(host).to_owned(),
            parsed.port(),
        ))
    }
    matches!((site(current), site(target)), (Some(a), Some(b)) if a != b)
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;

    #[test]
    fn counts_match_what_close_others_and_below_close() {
        let mut mgr = TabManager::new();
        let pinned = mgr.open_tab("https://pinned.test/");
        let a = mgr.open_tab("https://a.test/");
        let b = mgr.open_tab("https://b.test/");
        let c = mgr.open_tab("https://c.test/");
        let d = mgr.open_tab("https://d.test/");
        assert!(mgr.set_pinned(pinned, true));
        // Pinned tabs are a separate section, so they are never counted for a normal tab.
        assert_eq!(mgr.others_count(b), 3);
        assert_eq!(mgr.below_count(a), 3);
        assert_eq!(mgr.below_count(d), 0);
        assert_eq!(mgr.others_count(pinned), 0);
        assert_eq!(mgr.others_count(TabId(9_999)), 0);
        assert_eq!(mgr.below_count(c), 1);
        assert_eq!(mgr.close_others(b).len(), 3);
    }

    #[test]
    fn close_confirmation_rule() {
        assert!(needs_close_confirm(true, false, CONFIRM_CLOSE_MIN_TABS));
        assert!(!needs_close_confirm(
            true,
            false,
            CONFIRM_CLOSE_MIN_TABS - 1
        ));
        assert!(!needs_close_confirm(false, false, 20));
        assert!(!needs_close_confirm(true, true, 20));
    }

    #[test]
    fn archive_candidates_follow_activity_pin_and_use() {
        let mut mgr = TabManager::new();
        let old = mgr.open_tab("https://old.test/");
        let pinned = mgr.open_tab("https://pinned.test/");
        let current = mgr.open_tab("https://now.test/");
        assert!(mgr.set_pinned(pinned, true));
        mgr.set_last_active(old, 1_000);
        mgr.set_last_active(pinned, 1_000);
        mgr.stamp_active(9_000);
        assert_eq!(mgr.last_active_ms(current), 9_000);

        let picked = crate::archive::select_for_archive(
            &mgr.archive_candidates(&[]),
            1_000 + 8 * crate::archive::MS_PER_DAY,
            7,
        );
        assert_eq!(picked, [old]);
        // A tab shown elsewhere (split pane) is left alone.
        let picked = crate::archive::select_for_archive(
            &mgr.archive_candidates(&[old]),
            1_000 + 8 * crate::archive::MS_PER_DAY,
            7,
        );
        assert!(picked.is_empty());
    }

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
    fn closing_a_tab_does_not_load_a_closed_pin() {
        let mut tabs = TabManager::default();
        let (ids, _) = tabs.restore_tabs([
            ("https://pin.example/".into(), "Pin".into(), true, false),
            ("https://a.example/".into(), "A".into(), false, false),
            ("https://b.example/".into(), "B".into(), false, true),
        ]);
        tabs.set_last_active(ids[1], 5);
        tabs.set_close_selects_previous(true);
        // The tab above B is A, which is not a pin: it is shown even though it sleeps.
        assert_eq!(tabs.close_tab(ids[2]), Some(ids[1]));
        // Only the pin is left above A and it is closed, so a new tab is wanted.
        assert_eq!(tabs.close_tab(ids[1]), None);
        assert_eq!(tabs.pinned_count(), 1);
        assert_eq!(tabs.last_used_unpinned(), None);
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

    #[test]
    fn background_pinned_unread_clears_on_activate() {
        let mut mgr = TabManager::new();
        let t1 = mgr.open_tab("https://pinned.test/");
        assert!(mgr.set_pinned(t1, true));
        let t2 = mgr.open_tab("https://active.test/");
        assert_eq!(mgr.active_id(), Some(t2));

        // Background pinned tab title or load-finish sets unread dot.
        mgr.set_title(t1, "1 new message");
        assert!(mgr.get(t1).unwrap().unread);

        assert!(mgr.activate(t1));
        assert!(!mgr.get(t1).unwrap().unread);
    }

    #[test]
    fn jump_to_and_step_relative_and_close_others_below() {
        let mut mgr = TabManager::new();
        let t1 = mgr.open_tab("https://1.test/");
        let t2 = mgr.open_tab("https://2.test/");
        let t3 = mgr.open_tab("https://3.test/");
        let t4 = mgr.open_tab("https://4.test/");

        // Out-of-range Cmd+7 with 4 tabs does nothing.
        assert!(mgr.activate(t1));
        assert_eq!(mgr.jump_to(7), None);
        assert_eq!(mgr.active_id(), Some(t1));

        // Cmd+3 jumps to tab 3; Cmd+9 jumps to last tab.
        assert_eq!(mgr.jump_to(3), Some(t3));
        assert_eq!(mgr.jump_to(9), Some(t4));

        // Prev/Next wrap around.
        assert_eq!(mgr.step_relative(1), Some(t1));
        assert_eq!(mgr.step_relative(-1), Some(t4));

        // Close below t2 removes t3 and t4 only.
        assert_eq!(mgr.close_below(t2), vec![t3, t4]);
        let (views, _) = mgr.snapshot();
        assert_eq!(views.iter().map(|v| v.id).collect::<Vec<_>>(), vec![t1, t2]);

        // Close others keeps t2 only among normal tabs.
        assert_eq!(mgr.close_others(t2), vec![t1]);
        assert_eq!(mgr.snapshot().0.len(), 1);
    }

    #[test]
    fn only_a_different_host_leaves_the_site() {
        assert!(leaves_site(
            "https://example.com/a",
            "https://other.example/b"
        ));
        assert!(leaves_site(
            "http://localhost:3000/",
            "http://localhost:4000/"
        ));
        assert!(!leaves_site(
            "https://www.example.com/a",
            "https://example.com/b#c"
        ));
        assert!(!leaves_site("https://example.com/", "mailto:a@example.com"));
        assert!(!leaves_site("lethe://newtab/", "https://example.com/"));
    }

    #[test]
    fn closing_the_active_tab_can_select_the_one_above() {
        for (previous, expected) in [(false, 2), (true, 0)] {
            let mut mgr = TabManager::default();
            let ids: Vec<TabId> = (0..3)
                .map(|i| mgr.open_tab_at(i, format!("https://e{i}.example/")))
                .collect();
            mgr.set_close_selects_previous(previous);
            assert!(mgr.activate(ids[1]));
            assert_eq!(mgr.close_tab(ids[1]), Some(ids[expected]));
        }
    }

    #[test]
    fn only_local_pictures_are_saved_as_icons() {
        let mut tabs = TabManager::new();
        let local = tabs.open_tab("https://a.example/");
        let remote = tabs.open_tab("https://b.example/");
        tabs.set_favicon(local, Some("data:image/png;base64,AAA".into()));
        tabs.set_favicon(remote, Some("https://b.example/favicon.ico".into()));
        assert_eq!(
            tabs.saved_icons(),
            [Some("data:image/png;base64,AAA".to_owned()), None]
        );
        let (ids, _) = tabs.restore_tabs([("https://a.example/".into(), "A".into(), false, true)]);
        tabs.restore_icon(ids[0], "https://tracker.example/x.png".into());
        assert_eq!(tabs.saved_icons(), [None]);
        tabs.restore_icon(ids[0], "data:image/png;base64,AAA".into());
        assert!(tabs.saved_icons()[0].is_some());
    }

    #[test]
    fn the_icon_stays_while_the_tab_stays_on_its_site() {
        let mut tabs = TabManager::new();
        let id = tabs.open_tab("https://a.example/one");
        tabs.set_favicon(id, Some("data:image/png;base64,AAA".into()));
        tabs.set_loading(id, true, Some("https://a.example/two?q=1"));
        tabs.set_discarded(id, true);
        assert!(tabs.saved_icons()[0].is_some());
        tabs.set_loading(id, true, Some("https://b.example/two?q=1"));
        assert_eq!(tabs.saved_icons(), [None]);
    }
}
