//! Answering camera, microphone and location requests (FR-SEC-02, FR-SEC-03).
//!
//! A new site is always asked. Allow and Block are remembered, so the same site is not asked
//! again; Dismiss refuses once. A private window keeps its answers in memory only.

use crate::{App, WindowState, passwords};
use lethe_core::{
    ipc::{Event, SitePermissionView, TabId, ToastLevel},
    permissions::{self, Choice, Verdict},
    settings::SiteDefaults,
};
use lethe_platform_macos::{is_permission_waiting, system_capture_refused};
use lethe_store::{PermissionDecision, PermissionKind, Store};
use std::collections::HashMap;
use tao::window::WindowId;

/// Notifications are not listed: WKWebView gives pages no notification API.
const KINDS: [PermissionKind; 3] = [
    PermissionKind::Camera,
    PermissionKind::Microphone,
    PermissionKind::Location,
];

struct Waiting {
    window: WindowId,
    request_id: u64,
    tab: TabId,
    requester: String,
    top: String,
    kinds: Vec<PermissionKind>,
}

#[derive(Default)]
pub(crate) struct PermissionState {
    queue: Vec<Waiting>,
    /// The request each window is showing a dialog for.
    shown: HashMap<WindowId, u64>,
    /// Answers given in private windows, gone with the last one.
    private: HashMap<(String, PermissionKind), PermissionDecision>,
}

pub(crate) fn blocked_by_default(defaults: SiteDefaults, kind: PermissionKind) -> bool {
    match kind {
        PermissionKind::Camera => defaults.block_camera,
        PermissionKind::Microphone => defaults.block_microphone,
        PermissionKind::Location => defaults.block_location,
        PermissionKind::Notifications => false,
    }
}

fn choice_of(decision: PermissionDecision) -> Choice {
    match decision {
        PermissionDecision::Ask => Choice::Ask,
        PermissionDecision::Allow => Choice::Allow,
        PermissionDecision::Block => Choice::Block,
    }
}

fn decision_of(choice: Choice) -> PermissionDecision {
    match choice {
        Choice::Ask => PermissionDecision::Ask,
        Choice::Allow => PermissionDecision::Allow,
        Choice::Block => PermissionDecision::Block,
    }
}

impl PermissionState {
    fn choice(
        &self,
        store: Option<&Store>,
        private: bool,
        key: &str,
        kind: PermissionKind,
    ) -> Choice {
        let normal = store
            .and_then(|s| s.list_permissions(key).ok())
            .and_then(|rows| rows.into_iter().find(|r| r.permission == kind))
            .map_or(Choice::Ask, |r| choice_of(r.decision));
        if !private {
            return normal;
        }
        let own = self
            .private
            .get(&(key.to_owned(), kind))
            .map_or(Choice::Ask, |d| choice_of(*d));
        permissions::private_choice(own, normal)
    }

    pub(crate) fn set(
        &mut self,
        store: Option<&Store>,
        private: bool,
        key: &str,
        kind: PermissionKind,
        decision: PermissionDecision,
    ) {
        if private {
            if decision == PermissionDecision::Ask {
                self.private.remove(&(key.to_owned(), kind));
            } else {
                self.private.insert((key.to_owned(), kind), decision);
            }
        } else if let Some(store) = store
            && let Err(e) = store.set_permission(key, kind, decision)
        {
            tracing::warn!(%e, "permission not saved");
        }
    }

    /// The rows of Site info: the site's own, then sites embedded in it that were answered.
    pub(crate) fn rows(
        &self,
        store: Option<&Store>,
        private: bool,
        origin: &str,
    ) -> Vec<SitePermissionView> {
        let view = |key: &str, site: Option<String>, kind: PermissionKind| SitePermissionView {
            origin: key.to_owned(),
            site,
            permission: kind.as_str().to_owned(),
            decision: decision_of(self.choice(store, private, key, kind))
                .as_str()
                .to_owned(),
        };
        let mut out: Vec<SitePermissionView> =
            KINDS.iter().map(|k| view(origin, None, *k)).collect();
        let mut embedded: Vec<(String, PermissionKind)> = store
            .and_then(|s| s.list_embedded_permissions(origin).ok())
            .unwrap_or_default();
        if private {
            let suffix = format!("^{origin}");
            embedded.extend(
                self.private
                    .keys()
                    .filter(|(key, _)| key.ends_with(&suffix))
                    .cloned(),
            );
        }
        embedded.sort_by(|a, b| (&a.0, a.1.as_str()).cmp(&(&b.0, b.1.as_str())));
        embedded.dedup();
        for (key, kind) in embedded {
            let site = key.split('^').next().map(str::to_owned);
            let row = view(&key, site, kind);
            // A normal window's allow does not reach a private one, so there is nothing to show.
            if row.decision != "ask" {
                out.push(row);
            }
        }
        out
    }

    /// A site with no answer of its own gets the Sites default for that kind: ask, or block.
    fn verdict(
        &self,
        store: Option<&Store>,
        private: bool,
        defaults: SiteDefaults,
        waiting: &Waiting,
    ) -> Verdict {
        let key = permissions::key(&waiting.requester, &waiting.top);
        let choices: Vec<Choice> = waiting
            .kinds
            .iter()
            .map(|kind| match self.choice(store, private, &key, *kind) {
                Choice::Ask if blocked_by_default(defaults, *kind) => Choice::Block,
                other => other,
            })
            .collect();
        permissions::verdict(&choices)
    }
}

impl App {
    pub(crate) fn on_permission_request(
        &mut self,
        tab: TabId,
        request_id: u64,
        requester: String,
        top: String,
        wants: [bool; 3],
    ) {
        let Some(window) = self.window_for_tab(tab) else {
            return;
        };
        let kinds = KINDS
            .iter()
            .zip(wants)
            .filter_map(|(kind, wanted)| wanted.then_some(*kind))
            .collect();
        self.permissions.queue.push(Waiting {
            window,
            request_id,
            tab,
            requester,
            top,
            kinds,
        });
        self.pump_permissions();
    }

    /// Answer what is already decided, drop what the page no longer waits for, and show the next
    /// question for each window's visible tab.
    pub(crate) fn pump_permissions(&mut self) {
        if self.permissions.queue.is_empty() && self.permissions.shown.is_empty() {
            return;
        }
        let mut queue = std::mem::take(&mut self.permissions.queue);
        queue.retain(|waiting| {
            if !is_permission_waiting(waiting.request_id) {
                return false;
            }
            let Some(win) = self.windows.get(&waiting.window) else {
                return false;
            };
            let verdict = self.permissions.verdict(
                self.store.as_ref(),
                win.private,
                self.settings.sites,
                waiting,
            );
            if verdict == Verdict::Prompt {
                return true;
            }
            let allow = verdict == Verdict::Grant;
            win.views.answer_permission(waiting.request_id, allow);
            if allow {
                warn_if_macos_refuses(win, &waiting.kinds);
            }
            false
        });
        let windows = &self.windows;
        self.permissions.shown.retain(|window, request_id| {
            let still = queue.iter().any(|w| w.request_id == *request_id);
            if !still && let Some(win) = windows.get(window) {
                win.push_event(&Event::PermissionPromptCancel {
                    request_id: *request_id,
                });
            }
            still
        });
        for waiting in &queue {
            let visible = self
                .windows
                .get(&waiting.window)
                .is_some_and(|win| win.chrome_ready && win.target_tab_id() == Some(waiting.tab));
            // Never over another dialog: it stays queued until that one closes.
            if !visible
                || self.permissions.shown.contains_key(&waiting.window)
                || !passwords::open_dialog(self, waiting.window, "permission_prompt")
            {
                continue;
            }
            self.permissions
                .shown
                .insert(waiting.window, waiting.request_id);
            if let Some(win) = self.windows.get(&waiting.window) {
                win.push_event(&Event::PermissionPrompt {
                    request_id: waiting.request_id,
                    origin: waiting.requester.clone(),
                    embedded_in: (waiting.requester != waiting.top).then(|| waiting.top.clone()),
                    permissions: waiting
                        .kinds
                        .iter()
                        .map(|k| k.as_str().to_owned())
                        .collect(),
                });
            }
        }
        self.permissions.queue = queue;
    }

    /// The user's answer in the dialog: "allow", "block", or anything else for Dismiss.
    pub(crate) fn respond_permission(&mut self, request_id: u64, decision: &str) {
        let Some(at) = self
            .permissions
            .queue
            .iter()
            .position(|w| w.request_id == request_id)
        else {
            return;
        };
        let waiting = self.permissions.queue.remove(at);
        self.permissions.shown.remove(&waiting.window);
        let Some(win) = self.windows.get(&waiting.window) else {
            return;
        };
        let decision = PermissionDecision::parse(decision);
        if decision != PermissionDecision::Ask {
            let key = permissions::key(&waiting.requester, &waiting.top);
            for kind in &waiting.kinds {
                self.permissions
                    .set(self.store.as_ref(), win.private, &key, *kind, decision);
            }
        }
        let allow = decision == PermissionDecision::Allow;
        win.views.answer_permission(waiting.request_id, allow);
        if allow {
            warn_if_macos_refuses(win, &waiting.kinds);
        }
        self.pump_permissions();
    }

    /// Private answers end with the last private window.
    pub(crate) fn forget_private_permissions_if_done(&mut self) {
        if !self.windows.values().any(|w| w.private) {
            self.permissions.private.clear();
        }
    }
}

fn warn_if_macos_refuses(win: &WindowState, kinds: &[PermissionKind]) {
    let mut refused = Vec::new();
    if kinds.contains(&PermissionKind::Camera) && system_capture_refused(true) {
        refused.push("Camera");
    }
    if kinds.contains(&PermissionKind::Microphone) && system_capture_refused(false) {
        refused.push("Microphone");
    }
    if !refused.is_empty() {
        warn_system_blocked(win, &refused.join(" and "));
    }
}

pub(crate) fn warn_system_blocked(win: &WindowState, what: &str) {
    win.push_event(&Event::Toast {
        level: ToastLevel::Warning,
        message: format!("macOS is blocking {} for Lethe", what.to_lowercase()),
        detail: Some(format!(
            "Turn it on in System Settings > Privacy & Security > {what}."
        )),
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn private_answers_stay_in_memory_and_ignore_normal_allows() {
        let mut state = PermissionState::default();
        let site = "https://a.example";
        state.set(
            None,
            true,
            site,
            PermissionKind::Camera,
            PermissionDecision::Allow,
        );
        assert_eq!(
            state.choice(None, true, site, PermissionKind::Camera),
            Choice::Allow
        );
        assert_eq!(
            state.choice(None, false, site, PermissionKind::Camera),
            Choice::Ask
        );
        state.set(
            None,
            true,
            "https://video.example^https://a.example",
            PermissionKind::Camera,
            PermissionDecision::Block,
        );
        let rows = state.rows(None, true, site);
        assert_eq!(rows.len(), 4);
        assert_eq!(rows[3].site.as_deref(), Some("https://video.example"));
        assert_eq!(rows[3].decision, "block");
    }
}
