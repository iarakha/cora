//! Custom `WKNavigationDelegate` wrapping Wry's delegate to catch navigation failures,
//! and TLS server-trust challenges (FR-ERR-01, FR-ERR-02, FR-SEC-05). HTTP error pages from the
//! server, such as a 404, are shown as the server sent them (01 OD-15).

use crate::{Error, Ev, cert_error, cert_trust};
use block2::DynBlock;
use lethe_core::ipc::TabId;
use objc2::{
    ClassType, DefinedClass, MainThreadMarker, MainThreadOnly, define_class, msg_send,
    rc::Retained,
    runtime::{NSObject, ProtocolObject},
};
use objc2_foundation::{
    NSError, NSObjectProtocol, NSString, NSURL, NSURLAuthenticationChallenge,
    NSURLAuthenticationMethodServerTrust, NSURLCredential, NSURLErrorFailingURLErrorKey,
    NSURLSessionAuthChallengeDisposition,
};
use objc2_web_kit::{
    WKBackForwardListItem, WKDownload, WKNavigation, WKNavigationAction, WKNavigationActionPolicy,
    WKNavigationDelegate, WKNavigationResponse, WKNavigationResponsePolicy, WKNavigationType,
    WKWebView,
};
use std::{
    cell::{Cell, RefCell},
    collections::HashSet,
    ffi::c_void,
    rc::Rc,
};
use tao::event_loop::EventLoopProxy;
use wry::{WebView, WebViewExtMacOS};

pub(crate) struct LetheNavigationDelegateIvars {
    tab: TabId,
    inner: Option<Retained<ProtocolObject<dyn WKNavigationDelegate>>>,
    tx: EventLoopProxy<Ev>,
    showing_error: Cell<bool>,
    allowed_insecure_hosts: Rc<RefCell<HashSet<String>>>,
    link_out_tabs: Rc<RefCell<HashSet<TabId>>>,
}

define_class!(
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[ivars = LetheNavigationDelegateIvars]
    pub(crate) struct LetheNavigationDelegate;

    // SAFETY: `NSObjectProtocol` has no additional requirements.
    unsafe impl NSObjectProtocol for LetheNavigationDelegate {}

    // SAFETY: the method signatures below match `WKNavigationDelegate`.
    unsafe impl WKNavigationDelegate for LetheNavigationDelegate {
        #[unsafe(method(webView:decidePolicyForNavigationAction:decisionHandler:))]
        fn navigation_policy(
            &self,
            web_view: &WKWebView,
            navigation_action: &WKNavigationAction,
            decision_handler: &DynBlock<dyn Fn(WKNavigationActionPolicy)>,
        ) {
            // SAFETY: `navigation_action` is valid; `request()` and `URL()` return owned Objective-C objects.
            let url_str = unsafe {
                navigation_action
                    .request()
                    .URL()
                    .and_then(|u| u.absoluteString())
                    .map(|s| s.to_string())
                    .unwrap_or_default()
            };
            if self.ivars().showing_error.get()
                && let Some(action) = cert_error::parse_error_action(&url_str)
            {
                decision_handler.call((WKNavigationActionPolicy::Cancel,));
                let _ = self.ivars().tx.send_event(Ev::ErrorAction {
                    tab: self.ivars().tab,
                    action,
                });
                return;
            }
            // SAFETY: `targetFrame()` and `isMainFrame()` are standard WKNavigationAction getters.
            let is_main = unsafe {
                navigation_action
                    .targetFrame()
                    .is_some_and(|f| f.isMainFrame())
            };
            if is_main
                && self
                    .ivars()
                    .link_out_tabs
                    .borrow()
                    .contains(&self.ivars().tab)
            {
                // SAFETY: plain getters on the action and the web view that WebKit passed in.
                let (clicked, current) = unsafe {
                    (
                        navigation_action.navigationType() == WKNavigationType::LinkActivated,
                        web_view.URL().and_then(|u| u.absoluteString()),
                    )
                };
                let current = current.map(|s| s.to_string()).unwrap_or_default();
                if clicked && lethe_core::tabs::leaves_site(&current, &url_str) {
                    decision_handler.call((WKNavigationActionPolicy::Cancel,));
                    let _ = self.ivars().tx.send_event(Ev::PinnedLink {
                        tab: self.ivars().tab,
                        url: url_str,
                    });
                    return;
                }
            }
            if is_main {
                // SAFETY: plain getters on the action and the web view that WebKit passed in.
                let (clicked, private) = unsafe {
                    (
                        navigation_action.navigationType() == WKNavigationType::LinkActivated,
                        !web_view.configuration().websiteDataStore().isPersistent(),
                    )
                };
                if crate::https_first::must_stop(&url_str, private) {
                    decision_handler.call((WKNavigationActionPolicy::Cancel,));
                    let _ = self.ivars().tx.send_event(Ev::PlainHttp {
                        tab: self.ivars().tab,
                        url: url_str,
                        clicked,
                    });
                    return;
                }
            }
            if is_main && (url_str.starts_with("http://") || url_str.starts_with("https://")) {
                self.ivars().showing_error.set(false);
            }
            if let Some(inner) = &self.ivars().inner {
                // SAFETY: Forwarding to the retained original Wry navigation delegate on the main thread.
                unsafe {
                    inner.webView_decidePolicyForNavigationAction_decisionHandler(
                        web_view,
                        navigation_action,
                        decision_handler,
                    );
                }
            } else {
                decision_handler.call((WKNavigationActionPolicy::Allow,));
            }
        }

        #[unsafe(method(webView:decidePolicyForNavigationResponse:decisionHandler:))]
        fn navigation_policy_response(
            &self,
            web_view: &WKWebView,
            navigation_response: &WKNavigationResponse,
            decision_handler: &DynBlock<dyn Fn(WKNavigationResponsePolicy)>,
        ) {
            // A server's own 404 page is shown as it is (01 OD-15); every response goes to Wry.
            if let Some(inner) = &self.ivars().inner {
                // SAFETY: Forwarding to Wry's navigation delegate on the main thread.
                unsafe {
                    inner.webView_decidePolicyForNavigationResponse_decisionHandler(
                        web_view,
                        navigation_response,
                        decision_handler,
                    );
                }
            } else {
                decision_handler.call((WKNavigationResponsePolicy::Allow,));
            }
        }

        #[unsafe(method(webView:didCommitNavigation:))]
        fn did_commit_navigation(&self, web_view: &WKWebView, navigation: Option<&WKNavigation>) {
            // A new document: whatever the old one asked for no longer applies.
            crate::permissions::forget_tab(self.ivars().tab);
            crate::appearance::draw_page_background(web_view);
            if self.ivars().showing_error.get() {
                return;
            }
            if let Some(inner) = &self.ivars().inner {
                // SAFETY: Forwarding to Wry's navigation delegate on the main thread.
                unsafe { inner.webView_didCommitNavigation(web_view, navigation) };
            }
        }

        #[unsafe(method(webView:didFinishNavigation:))]
        fn did_finish_navigation(&self, web_view: &WKWebView, navigation: Option<&WKNavigation>) {
            if self.ivars().showing_error.get() {
                return;
            }
            if let Some(inner) = &self.ivars().inner {
                // SAFETY: Forwarding to Wry's navigation delegate on the main thread.
                unsafe { inner.webView_didFinishNavigation(web_view, navigation) };
            }
        }

        #[unsafe(method(webView:didFailProvisionalNavigation:withError:))]
        fn did_fail_provisional(
            &self,
            web_view: &WKWebView,
            _navigation: Option<&WKNavigation>,
            error: &NSError,
        ) {
            self.handle_error(web_view, error);
        }

        #[unsafe(method(webView:didFailNavigation:withError:))]
        fn did_fail_navigation(
            &self,
            web_view: &WKWebView,
            _navigation: Option<&WKNavigation>,
            error: &NSError,
        ) {
            self.handle_error(web_view, error);
        }

        #[unsafe(method(webView:didReceiveAuthenticationChallenge:completionHandler:))]
        fn auth_challenge(
            &self,
            _web_view: &WKWebView,
            challenge: &NSURLAuthenticationChallenge,
            completion_handler: &DynBlock<
                dyn Fn(NSURLSessionAuthChallengeDisposition, *mut NSURLCredential),
            >,
        ) {
            // SAFETY: `protectionSpace()`, `authenticationMethod()`, and `host()` are Foundation getters.
            let (is_server_trust, host) = unsafe {
                let space = challenge.protectionSpace();
                let method = space.authenticationMethod();
                (
                    &*method == NSURLAuthenticationMethodServerTrust,
                    space.host().to_string(),
                )
            };
            if is_server_trust && self.ivars().allowed_insecure_hosts.borrow().contains(&host) {
                // SAFETY: `protectionSpace()` returns a valid NSURLProtectionSpace; `serverTrust`
                // returns a `SecTrustRef` (nullable pointer) valid for this challenge.
                let trust: *mut c_void = unsafe {
                    let space = challenge.protectionSpace();
                    msg_send![&*space, serverTrust]
                };
                if !trust.is_null() {
                    // SAFETY: `[NSURLCredential credentialForTrust:]` accepts a non-null `SecTrustRef`
                    // and returns an autoreleased/retained `NSURLCredential` or nil.
                    let cred: Option<Retained<NSURLCredential>> =
                        unsafe { msg_send![NSURLCredential::class(), credentialForTrust: trust] };
                    if let Some(cred) = cred {
                        completion_handler.call((
                            NSURLSessionAuthChallengeDisposition::UseCredential,
                            Retained::as_ptr(&cred) as *mut NSURLCredential,
                        ));
                        return;
                    }
                }
            }
            completion_handler.call((
                NSURLSessionAuthChallengeDisposition::PerformDefaultHandling,
                std::ptr::null_mut(),
            ));
        }

        #[unsafe(method(webView:navigationAction:didBecomeDownload:))]
        fn navigation_download_action(
            &self,
            web_view: &WKWebView,
            _navigation_action: &WKNavigationAction,
            download: &WKDownload,
        ) {
            crate::download_native::adopt(web_view, download, self.ivars().tx.clone());
        }

        #[unsafe(method(webView:navigationResponse:didBecomeDownload:))]
        fn navigation_download_response(
            &self,
            web_view: &WKWebView,
            _navigation_response: &WKNavigationResponse,
            download: &WKDownload,
        ) {
            crate::download_native::adopt(web_view, download, self.ivars().tx.clone());
        }

        #[unsafe(method(webViewWebContentProcessDidTerminate:))]
        fn web_content_process_did_terminate(&self, web_view: &WKWebView) {
            self.ivars().showing_error.set(true);
            let _ = self.ivars().tx.send_event(Ev::WebProcessTerminated {
                tab: self.ivars().tab,
            });
            if let Some(inner) = &self.ivars().inner {
                // SAFETY: Forwarding to Wry's navigation delegate on the main thread.
                unsafe { inner.webViewWebContentProcessDidTerminate(web_view) };
            }
        }
    }
);

impl LetheNavigationDelegate {
    fn new(
        tab: TabId,
        inner: Option<Retained<ProtocolObject<dyn WKNavigationDelegate>>>,
        tx: EventLoopProxy<Ev>,
        allowed_insecure_hosts: Rc<RefCell<HashSet<String>>>,
        link_out_tabs: Rc<RefCell<HashSet<TabId>>>,
        mtm: MainThreadMarker,
    ) -> Retained<Self> {
        let alloc = mtm.alloc::<Self>().set_ivars(LetheNavigationDelegateIvars {
            tab,
            inner,
            tx,
            showing_error: Cell::new(false),
            allowed_insecure_hosts,
            link_out_tabs,
        });
        // SAFETY: Initializing a freshly allocated `NSObject` subclass on the main thread.
        unsafe { msg_send![super(alloc), init] }
    }

    pub(crate) fn set_showing_error(&self, showing: bool) {
        self.ivars().showing_error.set(showing);
    }

    pub(crate) fn is_showing_error(&self) -> bool {
        self.ivars().showing_error.get()
    }

    fn handle_error(&self, web_view: &WKWebView, error: &NSError) {
        let domain = error.domain().to_string();
        let code = error.code();
        let Some(kind) = cert_error::classify_url_error(&domain, code) else {
            return;
        };
        // SAFETY: Reading `NSURLErrorFailingURLErrorKey` from `error.userInfo()`,
        // falling back to `web_view.URL()`.
        let failing_url = unsafe {
            let info = error.userInfo();
            info.objectForKey(NSURLErrorFailingURLErrorKey)
                .and_then(|obj| obj.downcast::<NSURL>().ok())
                .and_then(|u| u.absoluteString())
                .map(|s| s.to_string())
                .or_else(|| {
                    web_view
                        .URL()
                        .and_then(|u| u.absoluteString())
                        .map(|s| s.to_string())
                })
                .unwrap_or_default()
        };
        let cert = if kind == cert_error::ErrorKind::Certificate {
            cert_trust::report_from_error(error, &cert_error::extract_host(&failing_url))
        } else {
            None
        };
        self.ivars().showing_error.set(true);
        let _ = self.ivars().tx.send_event(Ev::NavigationFailed {
            tab: self.ivars().tab,
            kind,
            url: failing_url,
            code: Some(cert_error::format_error_code(&domain, code)),
            cert,
        });
    }
}

/// Attach `LetheNavigationDelegate` to `wv`, wrapping Wry's existing delegate.
/// Returns the retained delegate so the caller keeps it alive (`WKWebView.navigationDelegate` is weak).
pub(crate) fn attach_delegate(
    wv: &WebView,
    tab: TabId,
    tx: EventLoopProxy<Ev>,
    allowed_insecure_hosts: Rc<RefCell<HashSet<String>>>,
    link_out_tabs: Rc<RefCell<HashSet<TabId>>>,
) -> Result<Retained<LetheNavigationDelegate>, Error> {
    let mtm = MainThreadMarker::new().ok_or(Error::NotMainThread)?;
    let wk = wv.webview();
    // SAFETY: Running on the main thread; reading Wry's existing `navigationDelegate`.
    let inner = unsafe { wk.navigationDelegate() };
    let delegate =
        LetheNavigationDelegate::new(tab, inner, tx, allowed_insecure_hosts, link_out_tabs, mtm);
    let proto = ProtocolObject::from_ref(&*delegate);
    // SAFETY: Running on the main thread; `delegate` implements `WKNavigationDelegate` and is
    // retained by the caller for the lifetime of `wv`.
    unsafe { wk.setNavigationDelegate(Some(proto)) };
    Ok(delegate)
}

/// Show an HTML file from disk; it may read the files next to it and nothing else.
pub(crate) fn load_local_page(wv: &WebView, url: &str, folder: &std::path::Path) {
    if MainThreadMarker::new().is_none() {
        return;
    }
    let (Some(file), Some(folder)) = (
        NSURL::URLWithString(&NSString::from_str(url)),
        folder.to_str().map(NSString::from_str),
    ) else {
        return;
    };
    let folder = NSURL::fileURLWithPath_isDirectory(&folder, true);
    let wk = wv.webview();
    // SAFETY: On the main thread; both are valid `file:` URLs.
    unsafe { wk.loadFileURL_allowingReadAccessToURL(&file, &folder) };
}

/// Load a local HTML error/interstitial page without touching `window.ipc`.
pub(crate) fn load_error_html(
    wv: &WebView,
    delegate: Option<&LetheNavigationDelegate>,
    html: &str,
) -> Result<(), Error> {
    MainThreadMarker::new().ok_or(Error::NotMainThread)?;
    if let Some(d) = delegate {
        d.set_showing_error(true);
    }
    let ns_html = NSString::from_str(html);
    let wk = wv.webview();
    // SAFETY: Running on the main thread; `wk` and `ns_html` are valid references.
    unsafe { wk.loadHTMLString_baseURL(&ns_html, None) };
    Ok(())
}

fn item_is_real_page(item: &WKBackForwardListItem) -> bool {
    // SAFETY: `URL()` is a standard WKBackForwardListItem getter on the main thread.
    let url = unsafe { item.URL() }
        .absoluteString()
        .map(|s| s.to_string())
        .unwrap_or_default();
    !url.is_empty() && url != "about:blank"
}

/// True if `wv` has at least one non-error page in history (current or backList) to return to.
pub(crate) fn has_back_target(wv: &WebView) -> bool {
    if MainThreadMarker::new().is_none() {
        return false;
    }
    let wk = wv.webview();
    // SAFETY: Running on the main thread; `backForwardList` and its items are valid WebKit objects.
    unsafe {
        let list = wk.backForwardList();
        if let Some(cur) = list.currentItem()
            && item_is_real_page(&cur)
        {
            return true;
        }
        let back = list.backList();
        for i in 0..back.count() {
            let item = back.objectAtIndex(i);
            if item_is_real_page(&item) {
                return true;
            }
        }
    }
    false
}

/// Navigate back to the most recent non-error history item, skipping `loadHTMLString` entries.
pub(crate) fn go_back_skipping_errors(
    wv: &WebView,
    delegate: Option<&LetheNavigationDelegate>,
) -> Result<(), Error> {
    MainThreadMarker::new().ok_or(Error::NotMainThread)?;
    let wk = wv.webview();
    // SAFETY: Running on the main thread; reading `backForwardList` items owned by WebKit.
    let (cur_url, target) = unsafe {
        let list = wk.backForwardList();
        let cur_url = list
            .currentItem()
            .and_then(|c| c.URL().absoluteString().map(|s| s.to_string()))
            .unwrap_or_default();
        let back = list.backList();
        let mut found = None;
        for i in (0..back.count()).rev() {
            let item = back.objectAtIndex(i);
            if item_is_real_page(&item) {
                found = Some(item);
                break;
            }
        }
        (cur_url, found)
    };
    if let Some(d) = delegate {
        d.set_showing_error(false);
    }
    if let Some(item) = target {
        // SAFETY: Running on the main thread; `item` is a retained item from `wk.backForwardList`.
        unsafe { wk.goToBackForwardListItem(&item) };
    } else if !cur_url.is_empty() && cur_url != "about:blank" {
        wv.load_url(&cur_url)?;
    } else {
        wv.go_back()?;
    }
    Ok(())
}

/// Move a live `WKWebView` into `window`'s content view, preserving its history stack (FR-TAB-05).
pub(crate) fn reparent_webview(wv: &WebView, window: &tao::window::Window) -> Result<(), Error> {
    use objc2::runtime::AnyObject;
    use tao::platform::macos::WindowExtMacOS;

    MainThreadMarker::new().ok_or(Error::NotMainThread)?;
    let wk = wv.webview();
    let dst_ptr = window.ns_view() as *const AnyObject;
    if dst_ptr.is_null() {
        return Err(Error::NotMainThread);
    }
    // SAFETY: Running on the main thread; `wk` is a live `WKWebView` (`NSView` subclass) and
    // `dst_ptr` is the non-null content `NSView` owned by `window`.
    unsafe {
        let _: () = msg_send![&*wk, removeFromSuperview];
        let dst = &*dst_ptr;
        let _: () = msg_send![dst, addSubview: &*wk];
    }
    Ok(())
}

/// Ensure `wv` sits on top of sibling subviews in `window`'s content view (overlay z-order).
pub(crate) fn bring_webview_to_front(
    wv: &WebView,
    window: &tao::window::Window,
) -> Result<(), Error> {
    use objc2::runtime::AnyObject;
    use tao::platform::macos::WindowExtMacOS;

    MainThreadMarker::new().ok_or(Error::NotMainThread)?;
    let wk = wv.webview();
    let dst_ptr = window.ns_view() as *const AnyObject;
    if dst_ptr.is_null() {
        return Err(Error::NotMainThread);
    }
    // SAFETY: Re-adding an already-attached subview moves it to the top of AppKit's sibling z-order.
    unsafe {
        let dst = &*dst_ptr;
        let _: () = msg_send![dst, addSubview: &*wk];
    }
    Ok(())
}
