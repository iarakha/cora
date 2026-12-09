//! Copy legacy favorites through WebKit's default persistent data store, not its files.
use crate::Ev;
use std::{
    borrow::Cow,
    path::Path,
    time::{Duration, Instant},
};
use tao::{event_loop::EventLoopProxy, window::Window};
use wry::{NewWindowResponse, PageLoadEvent, WebView, WebViewBuilder, http::Response};

const OLD_URL: &str = "cora://newtab/index.html";
const NEW_URL: &str = "lethe://newtab/index.html";
const KEY: &str = "cora_newtab_favorites_v1";
const MARKER: &str = ".newtab-favorites-v1-copied";
const MAX_BYTES: usize = 1024 * 1024;

// Don't include favorites in debug output for event logging.
#[derive(Debug, Clone, Copy)]
pub enum Step {
    OldLoaded,
    Read,
    NewLoaded,
    Written,
}

pub struct Migration {
    view: WebView,
    tx: EventLoopProxy<Ev>,
    value: std::sync::Arc<std::sync::Mutex<Option<String>>>,
    pub deadline: Instant,
}

impl Migration {
    pub fn start(window: &Window, profile: &Path, tx: EventLoopProxy<Ev>) -> Option<Self> {
        if !matches!(profile.join(MARKER).try_exists(), Ok(false)) {
            return None;
        }
        let load_tx = tx.clone();
        let page = |expected: &'static str, uri: &wry::http::Uri| {
            Response::builder()
                .status(if uri == expected { 200 } else { 404 })
                .header("Content-Type", "text/html; charset=utf-8")
                .header("Content-Security-Policy", "default-src 'none'; base-uri 'none'; form-action 'none'; frame-ancestors 'none'")
                .body(Cow::Borrowed(b"<!doctype html><title></title>".as_slice()))
                .unwrap_or_default()
        };
        // Self-contained view: no IPC, no page scripts/resources, only two exact URLs.
        let view = WebViewBuilder::new()
            .with_visible(false)
            .with_focused(false)
            .with_devtools(false)
            .with_custom_protocol("cora".into(), move |_, req| page(OLD_URL, req.uri()))
            .with_custom_protocol("lethe".into(), move |_, req| page(NEW_URL, req.uri()))
            .with_navigation_handler(|url| url == OLD_URL || url == NEW_URL)
            .with_new_window_req_handler(|_, _| NewWindowResponse::Deny)
            .with_on_page_load_handler(move |event, url| {
                if matches!(event, PageLoadEvent::Finished) {
                    let step = match url.as_str() {
                        OLD_URL => Step::OldLoaded,
                        NEW_URL => Step::NewLoaded,
                        _ => return,
                    };
                    let _ = load_tx.send_event(Ev::FavoritesMigration(step));
                }
            })
            .with_url(OLD_URL)
            .build_as_child(window);
        match view {
            Ok(view) => Some(Self {
                view,
                tx,
                value: Default::default(),
                deadline: Instant::now() + Duration::from_secs(5),
            }),
            Err(error) => {
                tracing::warn!(%error, "could not open legacy New Tab storage");
                None
            }
        }
    }

    /// Returns true while work is pending. Missing/invalid input leaves both origins untouched.
    pub fn advance(&self, step: Step, profile: &Path) -> bool {
        match step {
            Step::OldLoaded => self.eval(
                &format!("location.href === '{OLD_URL}' ? localStorage.getItem('{KEY}') : false"),
                Step::Read,
            ),
            Step::Read => {
                let Some(raw) = self.take() else { return false };
                if raw == "null" {
                    mark_complete(profile);
                    return false;
                }
                let Some(value) = validated_favorites(&raw) else {
                    return false;
                };
                if let Ok(mut slot) = self.value.lock() {
                    *slot = Some(value);
                }
                self.view.load_url(NEW_URL).is_ok()
            }
            Step::NewLoaded => {
                let Some(value) = self.take() else {
                    return false;
                };
                self.eval(
                    &format!(
                        "(() => {{
                        if (location.href !== '{NEW_URL}') return false;
                        if (localStorage.getItem('{KEY}') === null)
                            localStorage.setItem('{KEY}', {value});
                        return true;
                    }})()"
                    ),
                    Step::Written,
                )
            }
            Step::Written => {
                if self.take().as_deref() == Some("true") {
                    mark_complete(profile);
                }
                false
            }
        }
    }

    fn take(&self) -> Option<String> {
        self.value.lock().ok()?.take()
    }

    fn eval(&self, script: &str, next: Step) -> bool {
        let value = self.value.clone();
        let tx = self.tx.clone();
        self.view
            .evaluate_script_with_callback(script, move |result| {
                if let Ok(mut slot) = value.lock() {
                    *slot = Some(result);
                }
                let _ = tx.send_event(Ev::FavoritesMigration(next));
            })
            .is_ok()
    }
}

// ponytail: one bit per profile prevents re-import after clearing website data.
// Use a versioned preference if more storage migrations need tracking.
fn mark_complete(profile: &Path) {
    if let Err(error) = std::fs::File::create_new(profile.join(MARKER))
        && error.kind() != std::io::ErrorKind::AlreadyExists
    {
        tracing::warn!(%error, "could not mark New Tab favorites migration complete");
    }
}

#[derive(serde::Deserialize, serde::Serialize)]
struct Favorite {
    title: String,
    url: String,
    icon: String,
}

fn validated_favorites(raw: &str) -> Option<String> {
    if raw.len() > MAX_BYTES {
        return None;
    }
    let saved = serde_json::from_str::<String>(raw).ok()?;
    let favorites = serde_json::from_str::<[Favorite; 6]>(&saved).ok()?;
    for f in &favorites {
        if f.title.trim().is_empty()
            || !matches!(
                f.icon.as_str(),
                "compass" | "book" | "globe" | "code" | "terminal" | "search"
            )
            || !url::Url::parse(&f.url)
                .is_ok_and(|url| matches!(url.scheme(), "http" | "https") && url.has_host())
        {
            return None;
        }
    }
    // Encode the validated JSON as a JS string argument, never as executable input.
    serde_json::to_string(&serde_json::to_string(&favorites).ok()?).ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{Value, json};

    #[test]
    fn migration_only_accepts_six_safe_favorites() -> Result<(), serde_json::Error> {
        let item = json!({"title": "Legacy 🚀 \"", "url": "https://legacy.invalid/?x=1", "icon": "compass"});
        let encode = |value: &Value| serde_json::to_string(&value.to_string());
        let items = json!(vec![item.clone(); 6]);
        let literal = validated_favorites(&encode(&items)?);
        let decoded = literal
            .and_then(|s| serde_json::from_str::<String>(&s).ok())
            .and_then(|s| serde_json::from_str::<Value>(&s).ok());
        assert_eq!(decoded, Some(items));
        for (key, bad) in [
            ("url", json!("javascript:alert(1)")),
            ("url", json!("https://")),
            ("url", json!(1)),
            ("title", json!(null)),
            ("icon", json!("constructor")),
        ] {
            let mut bad_item = item.clone();
            bad_item[key] = bad;
            assert!(validated_favorites(&encode(&json!(vec![bad_item; 6]))?).is_none());
        }
        assert!(validated_favorites(&encode(&json!(vec![item; 5]))?).is_none());
        assert!(validated_favorites("null").is_none());
        Ok(())
    }
}
