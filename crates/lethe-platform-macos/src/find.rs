//! Find-in-page backed by WKWebView `findString:withConfiguration:` (FR-FIND-01).
//! Contains the crate's isolated `unsafe` calls into `objc2-web-kit`, each with a SAFETY note.

use crate::{Error, Ev};
use block2::RcBlock;
use lethe_core::ipc::TabId;
use objc2::MainThreadMarker;
use objc2_foundation::NSString;
use objc2_web_kit::{WKFindConfiguration, WKFindResult};
use serde::Deserialize;
use std::ptr::NonNull;
use tao::event_loop::EventLoopProxy;
use wry::{WebView, WebViewExtMacOS};

#[derive(Debug, Deserialize)]
struct JsMatchCount {
    active: usize,
    total: usize,
}

/// Start or step find-in-page on `wv`; results arrive via `Ev::FindMatch`.
pub(crate) fn find_in_webview(
    wv: &WebView,
    tab: TabId,
    query: &str,
    case_sensitive: bool,
    backwards: bool,
    tx: EventLoopProxy<Ev>,
) -> Result<(), Error> {
    if query.is_empty() {
        wv.evaluate_script("window.getSelection()?.removeAllRanges()")?;
        let _ = tx.send_event(Ev::FindMatch {
            tab,
            query: String::new(),
            active_match: 0,
            total_matches: 0,
        });
        return Ok(());
    }

    let mtm = MainThreadMarker::new().ok_or(Error::NotMainThread)?;
    let ns_query = NSString::from_str(query);
    // SAFETY: Running on the main thread (checked above); `WKFindConfiguration::new` allocates
    // and returns an initialized configuration instance owned by this scope.
    let cfg = unsafe { WKFindConfiguration::new(mtm) };
    // SAFETY: `cfg` is a valid, uniquely referenced `WKFindConfiguration` created above.
    unsafe {
        cfg.setCaseSensitive(case_sensitive);
        cfg.setBackwards(backwards);
        cfg.setWraps(true);
    }

    let owned_query = query.to_owned();
    let blk = RcBlock::new(move |result: NonNull<WKFindResult>| {
        // SAFETY: WebKit invokes the completion handler on the main thread with a valid
        // `WKFindResult` pointer valid for the duration of this closure.
        let found = unsafe { result.as_ref().matchFound() };
        let _ = tx.send_event(Ev::FindStepDone {
            tab,
            query: owned_query.clone(),
            case_sensitive,
            found,
        });
    });

    let wk = wv.webview();
    // SAFETY: Running on the main thread; `wk` is a valid `WKWebView` owned by `wv`,
    // `ns_query` and `cfg` are valid references for the call, and WebKit copies `blk`.
    unsafe { wk.findString_withConfiguration_completionHandler(&ns_query, Some(&cfg), &blk) };
    Ok(())
}

/// Clear active selection highlight on `wv`.
pub(crate) fn clear_find(wv: &WebView) -> Result<(), Error> {
    wv.evaluate_script("window.getSelection()?.removeAllRanges()")?;
    Ok(())
}

/// Stop an in-flight navigation on `wv`.
pub(crate) fn stop_loading(wv: &WebView) -> Result<(), Error> {
    MainThreadMarker::new().ok_or(Error::NotMainThread)?;
    let wk = wv.webview();
    // SAFETY: Running on the main thread; `wk` is a valid `WKWebView` owned by `wv`.
    unsafe { wk.stopLoading() };
    Ok(())
}

/// Reload `wv` without the cache, as Safari's Reload Page From Origin (U-11).
pub(crate) fn reload_from_origin(wv: &WebView) -> Result<(), Error> {
    MainThreadMarker::new().ok_or(Error::NotMainThread)?;
    let wk = wv.webview();
    // SAFETY: Running on the main thread; `wk` is a valid `WKWebView` owned by `wv`.
    let _ = unsafe { wk.reloadFromOrigin() };
    Ok(())
}

/// Compute `n of m` count in `wv` using a TreeWalker scan and report via `Ev::FindMatch`.
pub(crate) fn count_matches(
    wv: &WebView,
    tab: TabId,
    query: &str,
    case_sensitive: bool,
    tx: EventLoopProxy<Ev>,
) -> Result<(), Error> {
    let query_json = serde_json::to_string(query)?;
    let cs_lit = if case_sensitive { "true" } else { "false" };
    let script = format!(
        r#"JSON.stringify((() => {{
  const rawQ = {query_json};
  const cs = {cs_lit};
  if (!rawQ || !document.body) return {{ active: 0, total: 0 }};
  const walker = document.createTreeWalker(document.body, NodeFilter.SHOW_TEXT);
  let text = '';
  const starts = [];
  let node;
  while ((node = walker.nextNode())) {{
    const tag = node.parentElement ? node.parentElement.tagName : '';
    if (tag === 'SCRIPT' || tag === 'STYLE' || tag === 'NOSCRIPT') continue;
    starts.push([text.length, node]);
    text += node.textContent || '';
  }}
  const hay = cs ? text : text.toLowerCase();
  const needle = cs ? rawQ : rawQ.toLowerCase();
  const matches = [];
  let pos = 0;
  while ((pos = hay.indexOf(needle, pos)) !== -1) {{
    matches.push(pos);
    pos += Math.max(1, needle.length);
  }}
  let selOffset = -1;
  const sel = window.getSelection();
  if (sel && sel.rangeCount) {{
    const range = sel.getRangeAt(0);
    for (const [off, n] of starts) {{
      if (n === range.startContainer) {{
        selOffset = off + range.startOffset;
        break;
      }}
    }}
  }}
  let active = 0;
  if (selOffset >= 0) {{
    const idx = matches.findIndex((m) => selOffset >= m && selOffset < m + needle.length);
    if (idx >= 0) active = idx + 1;
  }}
  return {{ active, total: matches.length }};
}})())"#
    );
    let owned_query = query.to_owned();
    wv.evaluate_script_with_callback(&script, move |raw| {
        let (active_match, total_matches) = parse_count(&raw).unwrap_or((0, 0));
        let _ = tx.send_event(Ev::FindMatch {
            tab,
            query: owned_query.clone(),
            active_match,
            total_matches,
        });
    })?;
    Ok(())
}

fn parse_count(raw: &str) -> Option<(usize, usize)> {
    let inner = serde_json::from_str::<String>(raw).ok();
    let json_str = inner.as_deref().unwrap_or(raw);
    let parsed: JsMatchCount = serde_json::from_str(json_str).ok()?;
    Some((parsed.active, parsed.total))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_double_encoded_or_plain_match_count() {
        assert_eq!(parse_count(r#""{\"active\":2,\"total\":9}""#), Some((2, 9)));
        assert_eq!(parse_count(r#"{"active":1,"total":3}"#), Some((1, 3)));
        assert_eq!(parse_count("null"), None);
    }
}
