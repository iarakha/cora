//! Archive policy for inactive tabs (FR-TAB-16). Pure functions; the app owns the clock and the store.

use crate::ipc::TabId;
use std::time::{SystemTime, UNIX_EPOCH};

pub const MS_PER_DAY: i64 = 86_400_000;

/// Wall-clock time in epoch milliseconds. `LETHE_CLOCK_OFFSET_DAYS` shifts it for manual tests
/// (TC-FR-TAB-16-01), it is not a user setting.
pub fn now_ms() -> i64 {
    let base = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| i64::try_from(d.as_millis()).unwrap_or(i64::MAX));
    let offset_days: i64 = std::env::var("LETHE_CLOCK_OFFSET_DAYS")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(0);
    base.saturating_add(offset_days.saturating_mul(MS_PER_DAY))
}

/// What the policy needs to know about one tab.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ArchiveCandidate {
    pub id: TabId,
    pub pinned: bool,
    /// Active, shown in the split view, playing audio or otherwise in use right now.
    pub in_use: bool,
    /// Epoch ms the tab was last used; 0 means unknown, which is never archived.
    pub last_active_ms: i64,
}

/// Tabs to archive: unpinned, not in use, and unused for `days` days or more.
pub fn select_for_archive(tabs: &[ArchiveCandidate], now_ms: i64, days: u32) -> Vec<TabId> {
    let limit = i64::from(days).saturating_mul(MS_PER_DAY);
    tabs.iter()
        .filter(|t| !t.pinned && !t.in_use && t.last_active_ms > 0)
        .filter(|t| now_ms.saturating_sub(t.last_active_ms) >= limit)
        .map(|t| t.id)
        .collect()
}

/// Blank and internal start pages have nothing worth listing; they are closed, not archived.
pub fn is_worth_archiving(url: &str) -> bool {
    let u = url.trim();
    !(u.is_empty() || u == "about:blank" || u.starts_with("lethe://newtab"))
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    fn cand(id: u64, pinned: bool, in_use: bool, days_ago: i64, now: i64) -> ArchiveCandidate {
        ArchiveCandidate {
            id: TabId(id),
            pinned,
            in_use,
            last_active_ms: now - days_ago * MS_PER_DAY,
        }
    }

    #[test]
    fn archives_only_old_unpinned_unused_tabs() {
        let now = 100 * MS_PER_DAY;
        let tabs = [
            cand(1, false, false, 8, now),
            cand(2, false, false, 7, now),
            cand(3, false, false, 6, now),
            cand(4, true, false, 30, now),
            cand(5, false, true, 30, now),
            ArchiveCandidate {
                id: TabId(6),
                pinned: false,
                in_use: false,
                last_active_ms: 0,
            },
        ];
        assert_eq!(select_for_archive(&tabs, now, 7), [TabId(1), TabId(2)]);
        assert_eq!(select_for_archive(&tabs, now, 10), Vec::<TabId>::new());
    }

    #[test]
    fn blank_pages_are_not_worth_archiving() {
        assert!(!is_worth_archiving(""));
        assert!(!is_worth_archiving("lethe://newtab/index.html"));
        assert!(is_worth_archiving("https://example.com/"));
    }
}
