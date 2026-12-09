//! Bundled tracker/ad content blocking via WKContentRuleListStore (FR-SEC-04)
//! and executable file detection for downloads (FR-DL-04).

use crate::Error;
use block2::RcBlock;
use objc2::{MainThreadMarker, rc::Retained};
use objc2_foundation::{NSError, NSString};
use objc2_web_kit::{WKContentRuleList, WKContentRuleListStore, WKWebView};
use std::{cell::RefCell, path::Path, rc::Rc};

const RULE_LIST_ID: &str = "lethe-tracker-rules-v1";

/// Safari content-blocker JSON rules (compiled once by WebKit).
const TRACKER_RULES_JSON: &str = r#"[
  {"trigger":{"url-filter":".*doubleclick\\.net/.*","load-type":["third-party"]},"action":{"type":"block"}},
  {"trigger":{"url-filter":".*googlesyndication\\.com/.*","load-type":["third-party"]},"action":{"type":"block"}},
  {"trigger":{"url-filter":".*googletagmanager\\.com/.*","load-type":["third-party"]},"action":{"type":"block"}},
  {"trigger":{"url-filter":".*google-analytics\\.com/.*","load-type":["third-party"]},"action":{"type":"block"}},
  {"trigger":{"url-filter":".*scorecardresearch\\.com/.*","load-type":["third-party"]},"action":{"type":"block"}},
  {"trigger":{"url-filter":".*quantserve\\.com/.*","load-type":["third-party"]},"action":{"type":"block"}},
  {"trigger":{"url-filter":".*taboola\\.com/.*","load-type":["third-party"]},"action":{"type":"block"}},
  {"trigger":{"url-filter":".*outbrain\\.com/.*","load-type":["third-party"]},"action":{"type":"block"}},
  {"trigger":{"url-filter":".*adnxs\\.com/.*","load-type":["third-party"]},"action":{"type":"block"}},
  {"trigger":{"url-filter":".*facebook\\.net/.*","load-type":["third-party"]},"action":{"type":"block"}}
]"#;

#[derive(Clone, Default)]
pub(crate) struct BlockerHandle {
    compiled: Rc<RefCell<Option<Retained<WKContentRuleList>>>>,
    started: Rc<RefCell<bool>>,
}

impl BlockerHandle {
    pub fn ensure_compiled(&self) {
        if *self.started.borrow() {
            return;
        }
        let Some(mtm) = MainThreadMarker::new() else {
            return;
        };
        *self.started.borrow_mut() = true;
        let id = NSString::from_str(RULE_LIST_ID);
        let json = NSString::from_str(TRACKER_RULES_JSON);
        let slot = self.compiled.clone();
        // SAFETY: Main thread call to WKContentRuleListStore::defaultStore(mtm).
        let store = unsafe { WKContentRuleListStore::defaultStore(mtm) };
        let Some(store) = store else {
            return;
        };
        let block = RcBlock::new(move |list: *mut WKContentRuleList, _err: *mut NSError| {
            if !list.is_null() {
                // SAFETY: `list` is a non-null Objective-C pointer owned for this completion callback.
                if let Some(retained) = unsafe { Retained::retain(list) } {
                    *slot.borrow_mut() = Some(retained);
                }
            }
        });
        // SAFETY: `id` and `json` are valid NSString references on the main thread.
        unsafe {
            store.compileContentRuleListForIdentifier_encodedContentRuleList_completionHandler(
                Some(&id),
                Some(&json),
                Some(&block),
            );
        }
    }

    pub fn sync_webview(&self, wk: &WKWebView, enable: bool) -> Result<(), Error> {
        MainThreadMarker::new().ok_or(Error::NotMainThread)?;
        self.ensure_compiled();
        let Some(list) = self.compiled.borrow().clone() else {
            return Ok(());
        };
        // SAFETY: Main thread; reading WKWebViewConfiguration and WKUserContentController.
        unsafe {
            let uc = wk.configuration().userContentController();
            if enable {
                uc.addContentRuleList(&list);
            } else {
                uc.removeContentRuleList(&list);
            }
        }
        Ok(())
    }
}

/// True for macOS executable / installer bundles that warrant warning before opening (FR-DL-04).
pub fn is_executable_filename(name: &str) -> bool {
    let lower = name.trim().to_ascii_lowercase();
    Path::new(&lower)
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(|ext| {
            matches!(
                ext,
                "app"
                    | "dmg"
                    | "pkg"
                    | "mpkg"
                    | "command"
                    | "sh"
                    | "zsh"
                    | "bash"
                    | "scpt"
                    | "tool"
                    | "run"
            )
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn executable_detection_matches_macos_installers_and_scripts() {
        assert!(is_executable_filename("Installer.pkg"));
        assert!(is_executable_filename("Lethe.dmg"));
        assert!(is_executable_filename("run.command"));
        assert!(!is_executable_filename("notes.pdf"));
        assert!(!is_executable_filename("archive.zip"));
    }
}
