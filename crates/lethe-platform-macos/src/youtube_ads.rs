//! Block video ads on YouTube (U-18). YouTube serves ads from its own servers, so the rule list in
//! `blocker.rs` cannot stop them. A page script on YouTube removes the ad fields from the player data
//! (`adPlacements`, `playerAds`, ...) before the player reads them, hides ad slots in the page, and
//! skips an ad that still starts. Whether it acts is read from `window.__letheYtAds` each time, so the
//! switch applies to open tabs without a reload.

use crate::Error;
use objc2::{MainThreadMarker, MainThreadOnly};
use objc2_foundation::NSString;
use objc2_web_kit::{WKUserScript, WKUserScriptInjectionTime};
use std::sync::atomic::{AtomicBool, Ordering};
use wry::{WebView, WebViewExtMacOS};

static ON: AtomicBool = AtomicBool::new(false);

const PAGE_JS: &str = r#"(()=>{
if(!/(^|\.)youtube(-nocookie)?\.com$/.test(location.hostname)||window.__letheYtHook)return;
window.__letheYtHook=true;
const on=()=>window.__letheYtAds===true;
const KEYS=["adPlacements","adSlots","playerAds","adBreakHeartbeatParams"];
const prune=(o,d)=>{if(!o||typeof o!=="object"||d>4)return o;
  if(Array.isArray(o)){for(const x of o)prune(x,d+1);return o;}
  for(const k of KEYS){if(k in o)delete o[k];}
  if(o.playerResponse)prune(o.playerResponse,d+1);
  if(o.response)prune(o.response,d+1);
  return o;};
const jp=JSON.parse;
JSON.parse=function(){const r=jp.apply(this,arguments);try{if(on())prune(r,0);}catch(e){}return r;};
const rj=Response.prototype.json;
Response.prototype.json=function(){return rj.call(this).then(r=>{try{if(on())prune(r,0);}catch(e){}return r;});};
let ipr;
try{Object.defineProperty(window,"ytInitialPlayerResponse",{configurable:true,
  get(){return ipr;},set(v){ipr=on()?prune(v,0):v;}});}catch(e){}
const css="html[data-lethe-noads] :is(ytd-ad-slot-renderer,ytd-in-feed-ad-layout-renderer,ytd-banner-promo-renderer,ytd-display-ad-renderer,ytd-promoted-sparkles-web-renderer,ytd-promoted-video-renderer,ytd-companion-slot-renderer,ytd-player-legacy-desktop-watch-ads-renderer,#player-ads,#masthead-ad,.ytp-ad-overlay-container,ytm-promoted-sparkles-web-renderer,ad-slot-renderer){display:none!important}";
const tick=()=>{
  const root=document.documentElement;if(!root)return;
  root.toggleAttribute("data-lethe-noads",on());
  if(!document.getElementById("lethe-noads-style")&&document.head){
    const s=document.createElement("style");s.id="lethe-noads-style";s.textContent=css;document.head.appendChild(s);}
  if(!on())return;
  const p=document.querySelector(".html5-video-player.ad-showing");
  if(!p)return;
  const b=p.querySelector(".ytp-ad-skip-button,.ytp-ad-skip-button-modern,.ytp-skip-ad-button");
  if(b)b.click();
  const v=p.querySelector("video");
  if(v&&isFinite(v.duration)&&v.duration>0){v.muted=true;v.currentTime=v.duration;}
};
setInterval(tick,400);
})();"#;

/// Whether YouTube ads are blocked (Settings > Privacy & Security, under the blocker).
pub(crate) fn enabled() -> bool {
    ON.load(Ordering::Relaxed)
}

/// Set the mode for page views built from now on. Returns whether it changed.
pub fn set_enabled(on: bool) -> bool {
    ON.swap(on, Ordering::Relaxed) != on
}

fn flag_js(on: bool) -> String {
    format!("window.__letheYtAds={on};")
}

fn add_script(view: &WebView, source: &str) -> Result<(), Error> {
    let mtm = MainThreadMarker::new().ok_or(Error::NotMainThread)?;
    // SAFETY: standard WebKit configuration calls on the main thread; the script runs in the page
    // world in every frame (embedded players), before the page's own scripts.
    unsafe {
        let controller = view.webview().configuration().userContentController();
        let script = WKUserScript::initWithSource_injectionTime_forMainFrameOnly(
            WKUserScript::alloc(mtm),
            &NSString::from_str(source),
            WKUserScriptInjectionTime::AtDocumentStart,
            false,
        );
        controller.addUserScript(&script);
    }
    Ok(())
}

/// Install the page script and the current flag on a new page view.
pub(crate) fn attach(view: &WebView) -> Result<(), Error> {
    add_script(view, PAGE_JS)?;
    add_script(view, &flag_js(enabled()))
}

/// Apply a new flag to an open page view: now on the page shown, and for its next loads. Scripts
/// run in the order added, so the newest flag wins.
pub(crate) fn update(view: &WebView, on: bool) -> Result<(), Error> {
    let js = flag_js(on);
    add_script(view, &js)?;
    view.evaluate_script(&js)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn script_only_runs_on_youtube_and_reads_the_flag_lazily() {
        assert!(PAGE_JS.contains(r"youtube(-nocookie)?\.com$"));
        assert!(PAGE_JS.contains("window.__letheYtAds===true"));
        assert_eq!(flag_js(false), "window.__letheYtAds=false;");
    }
}
