//! Time-based tab sleep decisions (FR-TAB-13, FR-TAB-14, docs/03 ADR-005).
//!
//! Pure logic: no clock, no WebView. The caller passes `Instant`s, so tests use a fake clock.
//! The app asks a page whether it is safe to sleep (edited form, audio, call) only for a tab that
//! is already due, and sleeps it only when the answer is `Safe`.

use crate::{
    ipc::TabId,
    settings::{MAX_NEVER_SLEEP_SITES, PerformanceSettings},
};
use std::{
    collections::HashMap,
    net::IpAddr,
    time::{Duration, Instant},
};
use url::{Host, Url};

/// How long a pending page check blocks a second one (a hung page never answers).
pub const GUARD_TTL: Duration = Duration::from_secs(60);
/// Timed sleep also keeps the number of awake background tabs small: beyond the most recently used
/// [`AWAKE_CAP`], a tab sleeps once it is idle for [`CAP_IDLE`], without waiting the full delay.
pub const AWAKE_CAP: usize = 4;
pub const CAP_IDLE: Duration = Duration::from_secs(5 * 60);
/// Memory pressure at the warning level: one tab idle this long, then a pause. macOS can stay at
/// this level for hours on an 8 GB Mac, so tabs are given up slowly.
pub const WARNING_IDLE: Duration = Duration::from_secs(10 * 60);
pub const WARNING_PAUSE: Duration = Duration::from_secs(2 * 60);
/// At the critical level: up to this many tabs idle at least this long, at every check.
pub const CRITICAL_IDLE: Duration = Duration::from_secs(60);
pub const CRITICAL_BATCH: usize = 3;
/// How long to wait before asking again about a tab the page said must stay awake.
pub const RETRY_AFTER_UNSAFE: Duration = Duration::from_secs(120);

/// What the page check found for a tab that is due to sleep.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SleepVerdict {
    Safe,
    FormEdited,
    MediaPlaying,
    InCall,
    /// The page did not answer or answered something unexpected: keep it awake.
    Unknown,
}

impl SleepVerdict {
    /// Map the text a page returned from the sleep check script (JSON string, quotes included).
    pub fn from_page_reply(raw: &str) -> Self {
        match raw.trim().trim_matches('"') {
            "ok" => Self::Safe,
            "edited" => Self::FormEdited,
            "media" => Self::MediaPlaying,
            _ => Self::Unknown,
        }
    }
}

/// How short of memory macOS says it is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Pressure {
    Normal,
    Warning,
    Critical,
}

impl Pressure {
    /// The value of `kern.memorystatus_vm_pressure_level`; anything unknown counts as normal.
    pub fn from_level(level: i32) -> Self {
        match level {
            2 => Self::Warning,
            4 => Self::Critical,
            _ => Self::Normal,
        }
    }
}

/// Host of an `http(s)` style URL, lowercase, as `url` reports it (IPv6 in brackets).
pub fn host_of(url: &str) -> Option<String> {
    Url::parse(url)
        .ok()
        .and_then(|u| u.host_str().map(str::to_ascii_lowercase))
}

/// FR-TAB-14: `localhost`, `*.localhost`, `127.0.0.0/8` and `::1` count as local.
pub fn is_local_url(url: &str) -> bool {
    let Ok(parsed) = Url::parse(url) else {
        return false;
    };
    match parsed.host() {
        Some(Host::Domain(d)) => {
            let d = d.to_ascii_lowercase();
            d == "localhost" || d.ends_with(".localhost")
        }
        Some(Host::Ipv4(ip)) => IpAddr::V4(ip).is_loopback(),
        Some(Host::Ipv6(ip)) => IpAddr::V6(ip).is_loopback(),
        None => false,
    }
}

/// Turn what the user typed ("Example.com/path", "https://music.example.com") into a host.
/// A host also covers its subdomains. Returns `None` for anything that is not a plain host.
pub fn normalize_site(input: &str) -> Option<String> {
    let trimmed = input.trim();
    if trimmed.is_empty() || trimmed.len() > 512 || trimmed.chars().any(char::is_whitespace) {
        return None;
    }
    let with_scheme = if trimmed.contains("://") {
        trimmed.to_owned()
    } else {
        format!("http://{trimmed}")
    };
    let host = host_of(&with_scheme)?;
    // "*.example.com" is accepted as a spelling of "example.com" (a site covers its subdomains).
    let host = host.strip_prefix("*.").unwrap_or(&host).to_owned();
    (!host.is_empty() && host.len() <= 253 && !host.contains('*')).then_some(host)
}

/// Normalize, drop invalid entries and duplicates, keep order, cap the length.
pub fn normalize_site_list(items: &[String]) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for item in items {
        if let Some(h) = normalize_site(item)
            && !out.contains(&h)
        {
            out.push(h);
            if out.len() >= MAX_NEVER_SLEEP_SITES {
                break;
            }
        }
    }
    out
}

/// `entry` is a normalized host; it matches itself and every subdomain.
pub fn site_matches(host: &str, entry: &str) -> bool {
    host == entry
        || host
            .strip_suffix(entry)
            .is_some_and(|rest| rest.ends_with('.'))
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SleepPolicy {
    pub enabled: bool,
    pub after: Duration,
    pub never_sleep: Vec<String>,
    pub keep_localhost: bool,
}

impl SleepPolicy {
    pub fn from_settings(p: &PerformanceSettings) -> Self {
        Self {
            enabled: p.sleep_enabled,
            after: Duration::from_secs(u64::from(p.sleep_after_minutes) * 60),
            never_sleep: normalize_site_list(&p.never_sleep),
            keep_localhost: p.keep_localhost_awake,
        }
    }

    /// FR-TAB-14: this URL must never sleep.
    pub fn exempt(&self, url: &str) -> bool {
        if self.keep_localhost && is_local_url(url) {
            return true;
        }
        host_of(url).is_some_and(|h| self.never_sleep.iter().any(|e| site_matches(&h, e)))
    }
}

/// One tab as the sleep logic sees it.
#[derive(Debug, Clone, Copy)]
pub struct SleepTab<'a> {
    pub id: TabId,
    pub url: &'a str,
    /// The WebView exists (not already asleep).
    pub awake: bool,
    /// Active tab or the visible second pane of a split view.
    pub in_use: bool,
    /// Last known audio flag; the page check is still the authority.
    pub audio_playing: bool,
}

/// Last-active times, the back-off after a page check, and the saved page state of sleeping tabs.
#[derive(Debug, Default)]
pub struct SleepTracker {
    last_active: HashMap<TabId, Instant>,
    not_before: HashMap<TabId, Instant>,
    saved_state: HashMap<TabId, Vec<u8>>,
    last_pressure: Option<Instant>,
}

impl SleepTracker {
    /// The tab was just used or left: restart its idle clock.
    pub fn touch(&mut self, id: TabId, now: Instant) {
        self.last_active.insert(id, now);
        self.not_before.remove(&id);
    }

    /// Drop the idle clock (the saved page state stays until the tab wakes or closes).
    pub fn forget(&mut self, id: TabId) {
        self.last_active.remove(&id);
        self.not_before.remove(&id);
    }

    /// The tab is gone: drop everything kept for it.
    pub fn close(&mut self, id: TabId) {
        self.forget(id);
        self.saved_state.remove(&id);
    }

    /// Keep the page's interaction state (history, scroll) while the tab sleeps.
    pub fn stash_state(&mut self, id: TabId, state: Vec<u8>) {
        self.saved_state.insert(id, state);
    }

    /// Take the saved state when the tab wakes.
    pub fn take_state(&mut self, id: TabId) -> Option<Vec<u8>> {
        self.saved_state.remove(&id)
    }

    /// Tabs idle for at least `policy.after` (or [`CAP_IDLE`] beyond the [`AWAKE_CAP`]) that no
    /// rule keeps awake. In-use tabs restart their clock; tabs seen for the first time start theirs
    /// now.
    pub fn due(&mut self, policy: &SleepPolicy, tabs: &[SleepTab<'_>], now: Instant) -> Vec<TabId> {
        let mut awake = Vec::new();
        for t in tabs {
            if t.in_use {
                self.touch(t.id, now);
                continue;
            }
            let last = *self.last_active.entry(t.id).or_insert(now);
            if t.awake {
                awake.push((last, t));
            }
        }
        if !policy.enabled {
            return Vec::new();
        }
        let mut recent: Vec<(Instant, u64)> = awake.iter().map(|(l, t)| (*l, t.id.0)).collect();
        recent.sort_unstable_by(|a, b| b.cmp(a));
        recent.truncate(AWAKE_CAP);
        awake
            .into_iter()
            .filter(|(last, t)| {
                let wait = if recent.contains(&(*last, t.id.0)) {
                    policy.after
                } else {
                    policy.after.min(CAP_IDLE)
                };
                !t.audio_playing
                    && !policy.exempt(t.url)
                    && self.not_before.get(&t.id).is_none_or(|nb| now >= *nb)
                    && now.saturating_duration_since(*last) >= wait
            })
            .map(|(_, t)| t.id)
            .collect()
    }

    /// Tabs to sleep because memory is short (FR-TAB-12), least recently used first. The tab
    /// just left is never taken. See [`WARNING_IDLE`] and [`CRITICAL_IDLE`] for how many and how
    /// soon. The time-based switch and delay do not count here; every other rule does.
    pub fn due_under_pressure(
        &mut self,
        policy: &SleepPolicy,
        tabs: &[SleepTab<'_>],
        now: Instant,
        pressure: Pressure,
    ) -> Vec<TabId> {
        let mut allowed = Vec::new();
        let mut just_left = None;
        for t in tabs {
            if t.in_use {
                self.touch(t.id, now);
                continue;
            }
            let last = *self.last_active.entry(t.id).or_insert(now);
            if !t.awake {
                continue;
            }
            just_left = just_left.max(Some((last, t.id.0)));
            let waiting = self.not_before.get(&t.id).is_some_and(|nb| now < *nb);
            if !t.audio_playing && !waiting && !policy.exempt(t.url) {
                allowed.push((last, t.id));
            }
        }
        let (idle, batch, pause) = match pressure {
            Pressure::Normal => return Vec::new(),
            Pressure::Warning => (WARNING_IDLE, 1, WARNING_PAUSE),
            Pressure::Critical => (CRITICAL_IDLE, CRITICAL_BATCH, Duration::ZERO),
        };
        if self
            .last_pressure
            .is_some_and(|at| now.saturating_duration_since(at) < pause)
        {
            return Vec::new();
        }
        allowed.retain(|&(last, id)| {
            Some((last, id.0)) != just_left && now.saturating_duration_since(last) >= idle
        });
        allowed.sort_by_key(|&(last, id)| (last, id.0));
        let due: Vec<TabId> = allowed.into_iter().take(batch).map(|(_, id)| id).collect();
        if !due.is_empty() {
            self.last_pressure = Some(now);
        }
        due
    }

    /// A page check was sent for this tab; do not ask again until it answers or `GUARD_TTL` passes.
    pub fn begin_check(&mut self, id: TabId, now: Instant) {
        self.not_before.insert(id, now + GUARD_TTL);
    }

    /// The page answered. `true` means go ahead and sleep it; otherwise it is asked again later.
    pub fn finish_check(&mut self, id: TabId, verdict: SleepVerdict, now: Instant) -> bool {
        if verdict == SleepVerdict::Safe {
            self.not_before.remove(&id);
            true
        } else {
            self.not_before.insert(id, now + RETRY_AFTER_UNSAFE);
            false
        }
    }

    /// The tab is asleep: its clock is no longer needed until it wakes and is touched again.
    pub fn slept(&mut self, id: TabId) {
        self.forget(id);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn policy() -> SleepPolicy {
        SleepPolicy::from_settings(&PerformanceSettings::default())
    }

    fn tab(id: u64, url: &str) -> SleepTab<'_> {
        SleepTab {
            id: TabId(id),
            url,
            awake: true,
            in_use: false,
            audio_playing: false,
        }
    }

    #[test]
    fn tabs_beyond_the_awake_cap_sleep_sooner() {
        let start = Instant::now();
        let mut policy = policy();
        policy.enabled = true;
        policy.after = Duration::from_secs(30 * 60);
        let mut tracker = SleepTracker::default();
        // Tab 1 was used first, tab 6 last.
        for id in 1..=6 {
            tracker.touch(TabId(id), start + Duration::from_secs(id));
        }
        let tabs: Vec<SleepTab<'_>> = (1..=6).map(|id| tab(id, "https://a.example/")).collect();
        let at = |secs| start + Duration::from_secs(secs);
        assert_eq!(tracker.due(&policy, &tabs, at(299)), Vec::<TabId>::new());
        // Five minutes on, only the two beyond the cap.
        assert_eq!(
            tracker.due(&policy, &tabs, at(310)),
            vec![TabId(1), TabId(2)]
        );
        // The four recent ones wait the full delay.
        assert_eq!(tracker.due(&policy, &tabs, at(1900)).len(), 6);
        policy.enabled = false;
        assert_eq!(tracker.due(&policy, &tabs, at(1900)), Vec::<TabId>::new());
    }

    #[test]
    fn memory_pressure_takes_the_least_recently_used_allowed_tabs() {
        let start = Instant::now();
        let mut policy = policy();
        // Time-based sleep off must not switch this off.
        policy.enabled = false;
        policy.never_sleep = vec!["keep.example".into()];
        let mut tracker = SleepTracker::default();
        for (n, id) in [6, 7, 5, 1, 2, 3, 4].into_iter().enumerate() {
            tracker.touch(TabId(id), start + Duration::from_secs(n as u64));
        }
        let mut tabs: Vec<SleepTab<'_>> = (1..=5).map(|id| tab(id, "https://a.example/")).collect();
        tabs.push(tab(6, "https://keep.example/"));
        tabs.push(SleepTab {
            audio_playing: true,
            ..tab(7, "https://a.example/")
        });
        tabs.push(SleepTab {
            in_use: true,
            ..tab(8, "https://a.example/")
        });
        let mut due = |p, after: u64| {
            tracker.due_under_pressure(&policy, &tabs, start + Duration::from_secs(after), p)
        };
        let none = Vec::<TabId>::new();
        assert_eq!(due(Pressure::Normal, 3600), none);
        // Warning: nothing idle for less than ten minutes, then one tab every two minutes.
        assert_eq!(due(Pressure::Warning, 599), none);
        assert_eq!(due(Pressure::Warning, 700), vec![TabId(5)]);
        assert_eq!(due(Pressure::Warning, 730), none);
        assert_eq!(due(Pressure::Warning, 820), vec![TabId(5)]);
        // Critical: up to three at a time, and never the tab just left (4).
        assert_eq!(
            due(Pressure::Critical, 850),
            vec![TabId(5), TabId(1), TabId(2)]
        );
        let later = start + Duration::from_secs(1000);
        tracker.finish_check(TabId(5), SleepVerdict::FormEdited, later);
        assert_eq!(
            tracker.due_under_pressure(&policy, &tabs, later, Pressure::Critical),
            vec![TabId(1), TabId(2), TabId(3)]
        );
        assert_eq!(Pressure::from_level(2), Pressure::Warning);
        assert_eq!(Pressure::from_level(4), Pressure::Critical);
        assert_eq!(Pressure::from_level(1), Pressure::Normal);
    }

    #[test]
    fn local_hosts_are_recognized() {
        for url in [
            "http://localhost:3000/",
            "http://app.localhost/",
            "http://127.0.0.1:8080/x",
            "http://127.1.2.3/",
            "http://[::1]:5173/",
        ] {
            assert!(is_local_url(url), "{url}");
        }
        for url in [
            "https://example.com/",
            "http://notlocalhost.com/",
            "http://localhost.example.com/",
            "http://192.168.1.5/",
            "lethe://newtab/index.html",
        ] {
            assert!(!is_local_url(url), "{url}");
        }
    }

    #[test]
    fn site_entries_normalize_and_match_subdomains() {
        assert_eq!(
            normalize_site(" Example.COM/path?q=1 ").as_deref(),
            Some("example.com")
        );
        assert_eq!(
            normalize_site("https://Music.Example.com:8443/x").as_deref(),
            Some("music.example.com")
        );
        assert_eq!(normalize_site("not a host"), None);
        assert_eq!(normalize_site(""), None);
        assert_eq!(
            normalize_site("*.example.com").as_deref(),
            Some("example.com")
        );
        assert_eq!(normalize_site("a*b.com"), None);
        assert!(site_matches("example.com", "example.com"));
        assert!(site_matches("www.example.com", "example.com"));
        assert!(!site_matches("badexample.com", "example.com"));
        assert!(!site_matches("example.com", "www.example.com"));
        let list = normalize_site_list(&[
            "Example.com".into(),
            "example.com".into(),
            "junk entry".into(),
            "a.test".into(),
        ]);
        assert_eq!(list, vec!["example.com", "a.test"]);
    }

    #[test]
    fn tab_sleeps_only_after_the_delay() {
        let t0 = Instant::now();
        let mut tr = SleepTracker::default();
        let p = policy();
        let tabs = [tab(1, "https://example.com/")];
        assert!(
            tr.due(&p, &tabs, t0).is_empty(),
            "first sight starts the clock"
        );
        assert!(
            tr.due(&p, &tabs, t0 + Duration::from_secs(29 * 60))
                .is_empty()
        );
        assert_eq!(
            tr.due(&p, &tabs, t0 + Duration::from_secs(30 * 60)),
            vec![TabId(1)]
        );
    }

    #[test]
    fn active_tabs_never_sleep_and_leaving_restarts_the_clock() {
        let t0 = Instant::now();
        let mut tr = SleepTracker::default();
        let p = policy();
        let mut active = tab(1, "https://example.com/");
        active.in_use = true;
        assert!(
            tr.due(&p, &[active], t0 + Duration::from_secs(3 * 3600))
                .is_empty()
        );
        // Left at t0 + 3h: asleep only 30 minutes later.
        let idle = tab(1, "https://example.com/");
        let left = t0 + Duration::from_secs(3 * 3600);
        assert!(
            tr.due(&p, &[idle], left + Duration::from_secs(29 * 60))
                .is_empty()
        );
        assert_eq!(
            tr.due(&p, &[idle], left + Duration::from_secs(30 * 60)),
            vec![TabId(1)]
        );
    }

    #[test]
    fn disabled_policy_and_exceptions_keep_tabs_awake() {
        let t0 = Instant::now();
        let late = t0 + Duration::from_secs(10 * 3600);
        let tabs = [
            tab(1, "https://example.com/"),
            tab(2, "http://localhost:3000/"),
            tab(3, "https://music.example.org/play"),
        ];

        let off = PerformanceSettings {
            sleep_enabled: false,
            ..PerformanceSettings::default()
        };
        let mut tr = SleepTracker::default();
        tr.due(&SleepPolicy::from_settings(&off), &tabs, t0);
        assert!(
            tr.due(&SleepPolicy::from_settings(&off), &tabs, late)
                .is_empty()
        );

        let mut on = PerformanceSettings {
            never_sleep: vec!["example.org".into()],
            ..PerformanceSettings::default()
        };
        let p = SleepPolicy::from_settings(&on);
        let mut tr = SleepTracker::default();
        tr.due(&p, &tabs, t0);
        assert_eq!(
            tr.due(&p, &tabs, late),
            vec![TabId(1)],
            "localhost and listed site stay awake"
        );

        // Removing the exception, or turning localhost off, makes them sleep again.
        on.never_sleep.clear();
        on.keep_localhost_awake = false;
        let p = SleepPolicy::from_settings(&on);
        assert_eq!(tr.due(&p, &tabs, late), vec![TabId(1), TabId(2), TabId(3)]);
    }

    #[test]
    fn asleep_and_audible_tabs_are_skipped() {
        let t0 = Instant::now();
        let late = t0 + Duration::from_secs(3600);
        let mut asleep = tab(1, "https://a.test/");
        asleep.awake = false;
        let mut audible = tab(2, "https://b.test/");
        audible.audio_playing = true;
        let tabs = [asleep, audible, tab(3, "https://c.test/")];
        let p = policy();
        let mut tr = SleepTracker::default();
        tr.due(&p, &tabs, t0);
        assert_eq!(tr.due(&p, &tabs, late), vec![TabId(3)]);
    }

    #[test]
    fn page_reply_maps_to_verdicts() {
        assert_eq!(SleepVerdict::from_page_reply("\"ok\""), SleepVerdict::Safe);
        assert_eq!(
            SleepVerdict::from_page_reply("\"edited\""),
            SleepVerdict::FormEdited
        );
        assert_eq!(
            SleepVerdict::from_page_reply("\"media\""),
            SleepVerdict::MediaPlaying
        );
        assert_eq!(
            SleepVerdict::from_page_reply("\"error\""),
            SleepVerdict::Unknown
        );
        assert_eq!(SleepVerdict::from_page_reply(""), SleepVerdict::Unknown);
        assert_eq!(SleepVerdict::from_page_reply("null"), SleepVerdict::Unknown);
    }

    #[test]
    fn saved_state_survives_sleep_and_goes_on_wake_or_close() {
        let t0 = Instant::now();
        let mut tr = SleepTracker::default();
        tr.stash_state(TabId(1), vec![1, 2, 3]);
        tr.stash_state(TabId(2), vec![9]);
        tr.slept(TabId(1));
        assert_eq!(tr.take_state(TabId(1)), Some(vec![1, 2, 3]));
        assert_eq!(tr.take_state(TabId(1)), None);
        tr.touch(TabId(2), t0);
        tr.close(TabId(2));
        assert_eq!(tr.take_state(TabId(2)), None);
    }

    #[test]
    fn page_check_backs_off_and_unsafe_verdicts_keep_the_tab() {
        let t0 = Instant::now();
        let p = policy();
        let tabs = [tab(1, "https://example.com/")];
        let mut tr = SleepTracker::default();
        tr.due(&p, &tabs, t0);
        let due_at = t0 + Duration::from_secs(30 * 60);
        assert_eq!(tr.due(&p, &tabs, due_at), vec![TabId(1)]);

        tr.begin_check(TabId(1), due_at);
        assert!(
            tr.due(&p, &tabs, due_at + Duration::from_secs(30))
                .is_empty(),
            "check pending"
        );
        assert_eq!(
            tr.due(&p, &tabs, due_at + GUARD_TTL),
            vec![TabId(1)],
            "a hung page is asked again"
        );

        for verdict in [
            SleepVerdict::FormEdited,
            SleepVerdict::MediaPlaying,
            SleepVerdict::InCall,
            SleepVerdict::Unknown,
        ] {
            assert!(!tr.finish_check(TabId(1), verdict, due_at));
            assert!(
                tr.due(&p, &tabs, due_at + Duration::from_secs(60))
                    .is_empty()
            );
            assert_eq!(
                tr.due(&p, &tabs, due_at + RETRY_AFTER_UNSAFE),
                vec![TabId(1)]
            );
        }
        assert!(tr.finish_check(TabId(1), SleepVerdict::Safe, due_at));
    }
}
