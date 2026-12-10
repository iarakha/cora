//! Camera, microphone and location requests from pages (FR-SEC-02, FR-SEC-03).
//!
//! Camera and microphone arrive through `WKUIDelegate`; wry's own delegate would grant them, so
//! ours answers them and forwards everything else to wry's. WKWebView has no location permission
//! API on macOS, so a script replaces `navigator.geolocation`: the origin always comes from
//! WebKit, never from the message, and CoreLocation runs only while an allowed page is waiting.
//!
//! A request waits here until the app answers it. Dropping one answers "deny".

use crate::{Error, Ev};
use block2::{DynBlock, RcBlock};
use lethe_core::{ipc::TabId, passwords};
use objc2::{
    DefinedClass, MainThreadMarker, MainThreadOnly, define_class, msg_send,
    rc::Retained,
    runtime::{AnyClass, AnyObject, Bool, ProtocolObject, Sel},
};
use objc2_core_location::{
    CLAuthorizationStatus, CLLocation, CLLocationManager, CLLocationManagerDelegate,
};
use objc2_foundation::{
    NSArray, NSDictionary, NSError, NSNumber, NSObject, NSObjectProtocol, NSString,
};
use objc2_web_kit::{
    WKContentWorld, WKFrameInfo, WKMediaCaptureType, WKPermissionDecision, WKScriptMessage,
    WKScriptMessageHandler, WKSecurityOrigin, WKUIDelegate, WKUserContentController, WKUserScript,
    WKUserScriptInjectionTime, WKWebView,
};
use std::{
    cell::RefCell,
    rc::Rc,
    sync::atomic::{AtomicU64, Ordering},
};
use tao::event_loop::EventLoopProxy;
use wry::{WebView, WebViewExtMacOS};

#[link(name = "AVFoundation", kind = "framework")]
unsafe extern "C" {}

const HANDLER: &str = "letheGeo";
/// Ids are unique across windows, so an answer can never reach another window's request.
static NEXT_REQUEST: AtomicU64 = AtomicU64::new(1);

const GEO_JS: &str = r#"(() => {
  const port = window.webkit && window.webkit.messageHandlers.letheGeo;
  if (!port || !navigator.geolocation) return;
  const calls = new Map();
  let next = 1;
  const fail = (error, code, message) => {
    if (typeof error === "function") {
      setTimeout(() => error({ code, message, PERMISSION_DENIED: 1, POSITION_UNAVAILABLE: 2, TIMEOUT: 3 }), 0);
    }
  };
  const start = (success, error, once) => {
    if (typeof success !== "function") throw new TypeError("A success callback is required.");
    const id = next++;
    if (window.top !== window || !window.isSecureContext) {
      fail(error, 1, "User denied Geolocation");
      return id;
    }
    calls.set(id, { success, error, once });
    port.postMessage({ kind: "request", id });
    return id;
  };
  const geo = Object.freeze({
    getCurrentPosition(success, error) { start(success, error, true); },
    watchPosition(success, error) { return start(success, error, false); },
    clearWatch(id) { if (calls.delete(id)) port.postMessage({ kind: "clear", id }); },
  });
  Object.defineProperty(Navigator.prototype, "geolocation", { get: () => geo, configurable: true });
  Object.defineProperty(window, "__letheGeoReply", {
    value: (id, code, coords, time) => {
      const call = calls.get(id);
      if (!call) return;
      if (code || call.once) {
        calls.delete(id);
        port.postMessage({ kind: "clear", id });
      }
      if (code) fail(call.error, code, code === 1 ? "User denied Geolocation" : "Position unavailable");
      else call.success({ coords, timestamp: time });
    },
  });
})();"#;

const REPLY_JS: &str = "if (location.origin !== origin || !window.__letheGeoReply) return; \
    window.__letheGeoReply(id, code, coords, time);";

#[derive(Debug, Clone, Copy)]
struct Position {
    latitude: f64,
    longitude: f64,
    accuracy: f64,
    altitude: f64,
    vertical_accuracy: f64,
    course: f64,
    speed: f64,
    time_ms: f64,
}

type MediaHandler = RcBlock<dyn Fn(WKPermissionDecision)>;

/// The decision handler WebKit gave us. It must be called exactly once.
struct Media(Option<MediaHandler>);

impl Media {
    fn answer(mut self, allow: bool) {
        if let Some(handler) = self.0.take() {
            handler.call((if allow {
                WKPermissionDecision::Grant
            } else {
                WKPermissionDecision::Deny
            },));
        }
    }
}

impl Drop for Media {
    fn drop(&mut self) {
        if let Some(handler) = self.0.take() {
            handler.call((WKPermissionDecision::Deny,));
        }
    }
}

/// One `getCurrentPosition` or `watchPosition` call of a page.
struct GeoCall {
    tab: TabId,
    id: i64,
    origin: String,
    view: Retained<WKWebView>,
}

#[derive(Default)]
pub(crate) struct Pending {
    media: Vec<(u64, TabId, Media)>,
    geo_asking: Vec<(u64, GeoCall)>,
    geo_active: Vec<GeoCall>,
    manager: Option<Retained<CLLocationManager>>,
    manager_delegate: Option<Retained<LocationDelegate>>,
    last: Option<Position>,
}

pub(crate) type Shared = Rc<RefCell<Pending>>;

thread_local! {
    /// One list for the whole app (everything here runs on the main thread), so a tab moved to
    /// another window keeps its waiting requests.
    static PENDING: Shared = Shared::default();
}

fn pending() -> Shared {
    PENDING.with(Clone::clone)
}

/// The delegates of one content view; they live as long as the view does.
pub(crate) struct TabDelegates {
    _ui: Retained<LetheUiDelegate>,
    _geo: Retained<GeoHandler>,
}

pub(crate) struct UiIvars {
    tab: TabId,
    tx: EventLoopProxy<Ev>,
    inner: Option<Retained<ProtocolObject<dyn WKUIDelegate>>>,
}

define_class!(
    // SAFETY: `NSObject` subclass without `Drop`.
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "LetheUiDelegate"]
    #[ivars = UiIvars]
    pub(crate) struct LetheUiDelegate;

    impl LetheUiDelegate {
        #[unsafe(method(respondsToSelector:))]
        fn responds(&self, selector: Sel) -> Bool {
            // SAFETY: asking `NSObject` and the wrapped delegate what they implement.
            let own: Bool = unsafe { msg_send![super(self), respondsToSelector: selector] };
            Bool::new(
                own.as_bool()
                    || self.ivars().inner.as_ref().is_some_and(|inner| inner.respondsToSelector(selector)),
            )
        }

        #[unsafe(method(forwardingTargetForSelector:))]
        fn forwarding_target(&self, _selector: Sel) -> *const AnyObject {
            self.ivars().inner.as_ref().map_or(std::ptr::null(), |inner| {
                Retained::as_ptr(inner).cast::<AnyObject>()
            })
        }
    }

    unsafe impl NSObjectProtocol for LetheUiDelegate {}

    unsafe impl WKUIDelegate for LetheUiDelegate {
        #[unsafe(method(webView:requestMediaCapturePermissionForOrigin:initiatedByFrame:type:decisionHandler:))]
        fn request_media(
            &self,
            web_view: &WKWebView,
            _origin: &WKSecurityOrigin,
            frame: &WKFrameInfo,
            kind: WKMediaCaptureType,
            handler: &DynBlock<dyn Fn(WKPermissionDecision)>,
        ) {
            let media = Media(Some(handler.copy()));
            // The frame that called, not the origin WebKit names: for an embedded page that is the
            // site around it, and the embed must be asked about under its own name.
            // SAFETY: plain getter.
            let caller = unsafe { frame.securityOrigin() };
            let (Some(requester), Some(top)) = (origin_string(&caller), view_origin(web_view))
            else {
                return media.answer(false);
            };
            let request_id = NEXT_REQUEST.fetch_add(1, Ordering::Relaxed);
            let ivars = self.ivars();
            pending().borrow_mut().media.push((request_id, ivars.tab, media));
            let _ = ivars.tx.send_event(Ev::PermissionRequest {
                tab: ivars.tab,
                request_id,
                requester,
                top,
                camera: kind != WKMediaCaptureType::Microphone,
                microphone: kind != WKMediaCaptureType::Camera,
                location: false,
            });
        }
    }
);

pub(crate) struct GeoIvars {
    tab: TabId,
    tx: EventLoopProxy<Ev>,
}

define_class!(
    // SAFETY: `NSObject` subclass without `Drop`.
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "LetheGeoHandler"]
    #[ivars = GeoIvars]
    pub(crate) struct GeoHandler;

    unsafe impl NSObjectProtocol for GeoHandler {}

    unsafe impl WKScriptMessageHandler for GeoHandler {
        #[unsafe(method(userContentController:didReceiveScriptMessage:))]
        fn did_receive(&self, _controller: &WKUserContentController, message: &WKScriptMessage) {
            self.handle(message);
        }
    }
);

impl GeoHandler {
    fn handle(&self, message: &WKScriptMessage) {
        // SAFETY: plain getters on the message WebKit passed in, on the main thread.
        let (frame, body, view) =
            unsafe { (message.frameInfo(), message.body(), message.webView()) };
        // SAFETY: plain getters.
        let (main, origin) = unsafe { (frame.isMainFrame(), frame.securityOrigin()) };
        let (Some(view), Some(origin)) = (view, origin_string(&origin)) else {
            return;
        };
        let Ok(body) = body.downcast::<NSDictionary>() else {
            return;
        };
        if !main {
            return;
        }
        let field = |key: &str| body.objectForKey(&NSString::from_str(key));
        let kind = field("kind")
            .and_then(|v| v.downcast::<NSString>().ok())
            .map(|v| v.to_string());
        let Some(id) = field("id")
            .and_then(|v| v.downcast::<NSNumber>().ok())
            .map(|v| v.as_i64())
        else {
            return;
        };
        let ivars = self.ivars();
        let tab = ivars.tab;
        match kind.as_deref() {
            Some("request") => {
                let request_id = NEXT_REQUEST.fetch_add(1, Ordering::Relaxed);
                pending().borrow_mut().geo_asking.push((
                    request_id,
                    GeoCall {
                        tab,
                        id,
                        origin: origin.clone(),
                        view,
                    },
                ));
                let _ = ivars.tx.send_event(Ev::PermissionRequest {
                    tab,
                    request_id,
                    requester: origin.clone(),
                    top: origin,
                    camera: false,
                    microphone: false,
                    location: true,
                });
            }
            Some("clear") => {
                let shared = pending();
                let mut list = shared.borrow_mut();
                list.geo_active
                    .retain(|c| !(c.tab == tab && c.id == id && c.origin == origin));
                stop_if_idle(&list);
            }
            _ => {}
        }
    }
}

pub(crate) struct LocationIvars {
    tx: EventLoopProxy<Ev>,
}

define_class!(
    // SAFETY: `NSObject` subclass without `Drop`.
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "LetheLocationDelegate"]
    #[ivars = LocationIvars]
    pub(crate) struct LocationDelegate;

    unsafe impl NSObjectProtocol for LocationDelegate {}

    unsafe impl CLLocationManagerDelegate for LocationDelegate {
        #[unsafe(method(locationManager:didUpdateLocations:))]
        fn did_update(&self, _manager: &CLLocationManager, locations: &NSArray<CLLocation>) {
            let Some(location) = locations.lastObject() else {
                return;
            };
            let position = read_position(&location);
            let shared = pending();
            let mut list = shared.borrow_mut();
            list.last = Some(position);
            for call in &list.geo_active {
                reply(call, 0, Some(position));
            }
        }

        #[unsafe(method(locationManager:didFailWithError:))]
        fn did_fail(&self, _manager: &CLLocationManager, _error: &NSError) {
            for call in &pending().borrow().geo_active {
                reply(call, 2, None);
            }
        }

        #[unsafe(method(locationManagerDidChangeAuthorization:))]
        fn did_change(&self, manager: &CLLocationManager) {
            let shared = pending();
            // SAFETY: plain getter on the main thread.
            let status = unsafe { manager.authorizationStatus() };
            if is_refused(status) {
                let calls = std::mem::take(&mut shared.borrow_mut().geo_active);
                if !calls.is_empty() {
                    let _ = self.ivars().tx.send_event(Ev::SystemPermissionBlocked {
                        what: "Location Services",
                    });
                }
                for call in &calls {
                    reply(call, 1, None);
                }
            } else if status != CLAuthorizationStatus::NotDetermined
                && !shared.borrow().geo_active.is_empty()
            {
                // SAFETY: main thread.
                unsafe { manager.startUpdatingLocation() };
            }
        }
    }
);

fn is_refused(status: CLAuthorizationStatus) -> bool {
    status == CLAuthorizationStatus::Denied || status == CLAuthorizationStatus::Restricted
}

fn read_position(location: &CLLocation) -> Position {
    // SAFETY: plain getters on a location CoreLocation passed in.
    unsafe {
        let coordinate = location.coordinate();
        Position {
            latitude: coordinate.latitude,
            longitude: coordinate.longitude,
            accuracy: location.horizontalAccuracy(),
            altitude: location.altitude(),
            vertical_accuracy: location.verticalAccuracy(),
            course: location.course(),
            speed: location.speed(),
            time_ms: location.timestamp().timeIntervalSince1970() * 1000.0,
        }
    }
}

/// Answer one geolocation call, only if the page is still on the origin that asked.
fn reply(call: &GeoCall, code: i64, position: Option<Position>) {
    let Some(mtm) = MainThreadMarker::new() else {
        return;
    };
    let number = |v: f64| NSNumber::new_f64(v).into_super().into_super().into_super();
    let coords = position.map(|p| {
        let keys = [
            "latitude",
            "longitude",
            "accuracy",
            "altitude",
            "altitudeAccuracy",
            "heading",
            "speed",
        ]
        .map(NSString::from_str);
        let values: [Retained<AnyObject>; 7] = [
            p.latitude,
            p.longitude,
            p.accuracy,
            p.altitude,
            p.vertical_accuracy,
            p.course,
            p.speed,
        ]
        .map(number);
        let keys: Vec<&NSString> = keys.iter().map(Retained::as_ref).collect();
        NSDictionary::from_retained_objects(&keys, &values)
    });
    let names = ["origin", "id", "code", "coords", "time"].map(NSString::from_str);
    let values: [Retained<AnyObject>; 5] = [
        NSString::from_str(&call.origin).into_super().into_super(),
        number(call.id as f64),
        number(code as f64),
        coords.map_or_else(|| number(0.0), |c| c.into_super().into_super()),
        number(position.map_or(0.0, |p| p.time_ms)),
    ];
    let keys: Vec<&NSString> = names.iter().map(Retained::as_ref).collect();
    let arguments: Retained<NSDictionary<NSString, AnyObject>> =
        NSDictionary::from_retained_objects(&keys, &values);
    // SAFETY: main thread; the values travel as arguments, never as script text.
    unsafe {
        call.view
            .callAsyncJavaScript_arguments_inFrame_inContentWorld_completionHandler(
                &NSString::from_str(REPLY_JS),
                Some(&arguments),
                None,
                &WKContentWorld::pageWorld(mtm),
                None,
            );
    }
}

fn stop_if_idle(pending: &Pending) {
    if pending.geo_active.is_empty()
        && let Some(manager) = &pending.manager
    {
        // SAFETY: main thread.
        unsafe { manager.stopUpdatingLocation() };
    }
}

/// Start CoreLocation for an allowed call. macOS asks the user for its own permission first.
fn begin_location(tx: &EventLoopProxy<Ev>, call: GeoCall) {
    let Some(mtm) = MainThreadMarker::new() else {
        return;
    };
    let shared = pending();
    let mut list = shared.borrow_mut();
    if list.manager.is_none() {
        let this = LocationDelegate::alloc(mtm).set_ivars(LocationIvars { tx: tx.clone() });
        // SAFETY: initializing a freshly allocated `NSObject` subclass on the main thread.
        let delegate: Retained<LocationDelegate> = unsafe { msg_send![super(this), init] };
        // SAFETY: creating the manager on the main thread; the delegate is kept beside it.
        let manager = unsafe {
            let manager = CLLocationManager::new();
            manager.setDelegate(Some(ProtocolObject::from_ref(&*delegate)));
            manager
        };
        list.manager = Some(manager);
        list.manager_delegate = Some(delegate);
    }
    let Some(manager) = list.manager.clone() else {
        return;
    };
    // SAFETY: plain getter.
    let status = unsafe { manager.authorizationStatus() };
    if is_refused(status) {
        reply(&call, 1, None);
        let _ = tx.send_event(Ev::SystemPermissionBlocked {
            what: "Location Services",
        });
        return;
    }
    if let Some(position) = list.last {
        reply(&call, 0, Some(position));
    }
    list.geo_active.push(call);
    drop(list);
    // SAFETY: main thread; no borrow is held, in case CoreLocation calls the delegate back.
    unsafe {
        if status == CLAuthorizationStatus::NotDetermined {
            manager.requestWhenInUseAuthorization();
        }
        manager.startUpdatingLocation();
    }
}

/// Answer a waiting request. Returns false when it is gone (tab closed or navigated).
pub(crate) fn answer(tx: &EventLoopProxy<Ev>, request_id: u64, allow: bool) -> bool {
    let shared = pending();
    let mut list = shared.borrow_mut();
    if let Some(at) = list.media.iter().position(|(id, ..)| *id == request_id) {
        let (_, _, media) = list.media.remove(at);
        drop(list);
        media.answer(allow);
        return true;
    }
    if let Some(at) = list.geo_asking.iter().position(|(id, _)| *id == request_id) {
        let (_, call) = list.geo_asking.remove(at);
        drop(list);
        if allow {
            begin_location(tx, call);
        } else {
            reply(&call, 1, None);
        }
        return true;
    }
    false
}

/// Whether a request is still waiting for an answer.
pub fn is_permission_waiting(request_id: u64) -> bool {
    let shared = pending();
    let list = shared.borrow();
    list.media.iter().any(|(id, ..)| *id == request_id)
        || list.geo_asking.iter().any(|(id, _)| *id == request_id)
}

/// The tab closed, slept or moved to another page: drop what it was waiting for.
pub(crate) fn forget_tab(tab: TabId) {
    let shared = pending();
    let dropped = {
        let mut list = shared.borrow_mut();
        let (gone, kept): (Vec<_>, Vec<_>) = std::mem::take(&mut list.media)
            .into_iter()
            .partition(|(_, t, _)| *t == tab);
        list.media = kept;
        list.geo_asking.retain(|(_, c)| c.tab != tab);
        list.geo_active.retain(|c| c.tab != tab);
        stop_if_idle(&list);
        gone
    };
    // Denying happens here, with no borrow held.
    drop(dropped);
}

/// Wrap the view's UI delegate and add the location script, before its first page commits.
pub(crate) fn attach(
    view: &WebView,
    tab: TabId,
    tx: EventLoopProxy<Ev>,
) -> Result<TabDelegates, Error> {
    let mtm = MainThreadMarker::new().ok_or(Error::NotMainThread)?;
    let webview = view.webview();
    // SAFETY: plain getter on the main thread.
    let inner = unsafe { webview.UIDelegate() };
    let this = LetheUiDelegate::alloc(mtm).set_ivars(UiIvars {
        tab,
        tx: tx.clone(),
        inner,
    });
    // SAFETY: initializing a freshly allocated `NSObject` subclass on the main thread.
    let ui: Retained<LetheUiDelegate> = unsafe { msg_send![super(this), init] };
    let this = GeoHandler::alloc(mtm).set_ivars(GeoIvars { tab, tx });
    // SAFETY: as above.
    let geo: Retained<GeoHandler> = unsafe { msg_send![super(this), init] };
    let name = NSString::from_str(HANDLER);
    // SAFETY: standard WebKit configuration calls on the main thread.
    unsafe {
        webview.setUIDelegate(Some(ProtocolObject::from_ref(&*ui)));
        let world = WKContentWorld::pageWorld(mtm);
        let controller = webview.configuration().userContentController();
        controller.removeScriptMessageHandlerForName_contentWorld(&name, &world);
        controller.addScriptMessageHandler_contentWorld_name(
            ProtocolObject::from_ref(&*geo),
            &world,
            &name,
        );
        let script = WKUserScript::initWithSource_injectionTime_forMainFrameOnly(
            WKUserScript::alloc(mtm),
            &NSString::from_str(GEO_JS),
            WKUserScriptInjectionTime::AtDocumentStart,
            false,
        );
        controller.addUserScript(&script);
    }
    Ok(TabDelegates { _ui: ui, _geo: geo })
}

fn origin_string(origin: &WKSecurityOrigin) -> Option<String> {
    // SAFETY: plain getters.
    let (scheme, host, port) = unsafe {
        (
            origin.protocol().to_string(),
            origin.host().to_string(),
            origin.port(),
        )
    };
    let host = if host.contains(':') && !host.starts_with('[') {
        format!("[{host}]")
    } else {
        host
    };
    let port = if port > 0 {
        format!(":{port}")
    } else {
        String::new()
    };
    passwords::origin_of(&format!("{scheme}://{host}{port}/"))
}

/// The origin of the page in the address bar.
fn view_origin(view: &WKWebView) -> Option<String> {
    // SAFETY: plain getters on the main thread.
    let url = unsafe { view.URL() }?.absoluteString()?;
    passwords::origin_of(&url.to_string())
}

/// Whether macOS itself refuses Lethe the camera or microphone (System Settings > Privacy).
pub fn system_capture_refused(camera: bool) -> bool {
    let Some(class) = AnyClass::get(c"AVCaptureDevice") else {
        return false;
    };
    // `AVMediaTypeVideo` and `AVMediaTypeAudio`.
    let media = NSString::from_str(if camera { "vide" } else { "soun" });
    // SAFETY: a class method taking an `NSString` and returning `AVAuthorizationStatus`.
    let status: isize = unsafe { msg_send![class, authorizationStatusForMediaType: &*media] };
    // Restricted or denied.
    status == 1 || status == 2
}
