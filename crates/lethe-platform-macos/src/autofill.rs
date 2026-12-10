//! Seeing login forms and filling them (FR-SEC-07, docs/03 §9.2 T-008).
//!
//! The script and its message handler live in a named `WKContentWorld`, so the page cannot see or
//! call them. Only the main frame is watched, the origin comes from WebKit rather than from the
//! message, and a password is passed to the page as a script argument, never as script text.

use crate::{Error, Ev};
use block2::RcBlock;
use lethe_core::{
    ipc::TabId,
    passwords::{self, Secret},
};
use objc2::{
    DefinedClass, MainThreadMarker, MainThreadOnly, define_class, msg_send,
    rc::Retained,
    runtime::{AnyClass, AnyObject, Bool, ProtocolObject},
};
use objc2_foundation::{NSDictionary, NSError, NSObject, NSObjectProtocol, NSString};
use objc2_web_kit::{
    WKContentWorld, WKScriptMessage, WKScriptMessageHandler, WKUserContentController, WKUserScript,
    WKUserScriptInjectionTime,
};
use tao::event_loop::EventLoopProxy;
use wry::{WebView, WebViewExtMacOS};

const WORLD: &str = "lethe-passwords";
const HANDLER: &str = "lethePasswords";
/// Longest user name or password accepted from a page.
const MAX_FIELD: usize = 1024;

/// Shared by the watching and the filling script.
const FIELDS_JS: &str = r#"
const visible = (el) => el.getClientRects().length > 0;
const passwordField = (root) =>
  Array.from(root.querySelectorAll('input[type="password"]')).find(visible) || null;
const userField = (pass) => {
  const before = Array.from((pass.form || document).querySelectorAll('input')).filter(
    (i) => ['', 'text', 'email', 'tel'].includes((i.getAttribute('type') || '').toLowerCase())
      && visible(i) && (i.compareDocumentPosition(pass) & Node.DOCUMENT_POSITION_FOLLOWING));
  return before[before.length - 1] || null;
};
"#;

const WATCH_JS: &str = r#"
const handler = window.webkit.messageHandlers.lethePasswords;
let offered = false;
document.addEventListener('focusin', (ev) => {
  if (offered || !(ev.target instanceof HTMLInputElement)) return;
  const pass = passwordField(ev.target.form || document);
  if (!pass || (ev.target !== pass && ev.target !== userField(pass))) return;
  offered = true;
  handler.postMessage({ kind: 'focus' });
}, true);
let last = '';
const report = (root) => {
  const pass = passwordField(root);
  if (!pass || !pass.value) return;
  const user = userField(pass);
  const username = user ? user.value : '';
  const key = JSON.stringify([username, pass.value]);
  if (key === last) return;
  last = key;
  handler.postMessage({ kind: 'submit', username, password: pass.value });
};
document.addEventListener('submit', (ev) => report(ev.target), true);
document.addEventListener('click', (ev) => {
  const button = ev.target instanceof Element && ev.target.closest('button, input[type="submit"]');
  if (button && button.form && button.type === 'submit') report(button.form);
}, true);
document.addEventListener('keydown', (ev) => {
  if (ev.key === 'Enter' && ev.target instanceof HTMLInputElement) report(ev.target.form || document);
}, true);
"#;

const FILL_JS: &str = r#"
if (location.origin !== origin) return false;
const pass = passwordField(document);
if (!pass) return false;
const setter = Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value').set;
const set = (el, value) => {
  setter.call(el, value);
  el.dispatchEvent(new Event('input', { bubbles: true }));
  el.dispatchEvent(new Event('change', { bubbles: true }));
};
const user = userField(pass);
if (user && username) set(user, username);
set(pass, password);
return true;
"#;

pub(crate) struct Ivars {
    tab: TabId,
    tx: EventLoopProxy<Ev>,
}

define_class!(
    // SAFETY: `NSObject` has no subclassing requirements and the class does not implement `Drop`.
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "LethePasswordMessageHandler"]
    #[ivars = Ivars]
    struct MessageHandler;

    // SAFETY: `NSObjectProtocol` has no additional requirements.
    unsafe impl NSObjectProtocol for MessageHandler {}

    // SAFETY: the method signature matches `WKScriptMessageHandler`.
    unsafe impl WKScriptMessageHandler for MessageHandler {
        #[unsafe(method(userContentController:didReceiveScriptMessage:))]
        fn did_receive(&self, _controller: &WKUserContentController, message: &WKScriptMessage) {
            self.handle(message);
        }
    }
);

impl MessageHandler {
    fn handle(&self, message: &WKScriptMessage) {
        // SAFETY: plain getters on the message WebKit passed in, on the main thread.
        let (frame, body) = unsafe { (message.frameInfo(), message.body()) };
        // SAFETY: plain getter.
        if !unsafe { frame.isMainFrame() } {
            return;
        }
        // SAFETY: plain getters.
        let (scheme, host, port) = unsafe {
            let origin = frame.securityOrigin();
            (
                origin.protocol().to_string(),
                origin.host().to_string(),
                origin.port(),
            )
        };
        let port = if port > 0 {
            format!(":{port}")
        } else {
            String::new()
        };
        let Some(origin) = passwords::origin_of(&format!("{scheme}://{host}{port}/")) else {
            return;
        };
        let Ok(body) = body.downcast::<NSDictionary>() else {
            return;
        };
        let text = |key: &str| -> Option<String> {
            let value = body.objectForKey(&NSString::from_str(key))?;
            let value = value.downcast::<NSString>().ok()?.to_string();
            (value.len() <= MAX_FIELD).then_some(value)
        };
        let tab = self.ivars().tab;
        let event = match text("kind").as_deref() {
            Some("focus") => Ev::LoginFieldFocused { tab, origin },
            Some("submit") => {
                let (Some(username), Some(password)) = (text("username"), text("password")) else {
                    return;
                };
                Ev::LoginSubmitted {
                    tab,
                    origin,
                    username,
                    password: Secret::new(password),
                }
            }
            _ => return,
        };
        let _ = self.ivars().tx.send_event(event);
    }
}

/// Add the watcher to a new content view, before its first page commits.
pub(crate) fn attach(view: &WebView, tab: TabId, tx: EventLoopProxy<Ev>) -> Result<(), Error> {
    let mtm = MainThreadMarker::new().ok_or(Error::NotMainThread)?;
    let this = MessageHandler::alloc(mtm).set_ivars(Ivars { tab, tx });
    // SAFETY: initializing a freshly allocated `NSObject` subclass on the main thread.
    let handler: Retained<MessageHandler> = unsafe { msg_send![super(this), init] };
    let name = NSString::from_str(HANDLER);
    let source = NSString::from_str(&format!("(() => {{{FIELDS_JS}{WATCH_JS}}})();"));
    // SAFETY: standard WebKit configuration calls on the main thread.
    unsafe {
        let world = WKContentWorld::worldWithName(&NSString::from_str(WORLD), mtm);
        let controller = view.webview().configuration().userContentController();
        controller.removeScriptMessageHandlerForName_contentWorld(&name, &world);
        controller.addScriptMessageHandler_contentWorld_name(
            ProtocolObject::from_ref(&*handler),
            &world,
            &name,
        );
        let script = WKUserScript::initWithSource_injectionTime_forMainFrameOnly_inContentWorld(
            WKUserScript::alloc(mtm),
            &source,
            WKUserScriptInjectionTime::AtDocumentEnd,
            true,
            &world,
        );
        controller.addUserScript(&script);
    }
    Ok(())
}

/// Put the account into the page's login form, if the page is still on `origin`.
pub(crate) fn fill(
    view: &WebView,
    origin: &str,
    username: &str,
    password: &Secret,
) -> Result<(), Error> {
    let mtm = MainThreadMarker::new().ok_or(Error::NotMainThread)?;
    let keys = [
        NSString::from_str("origin"),
        NSString::from_str("username"),
        NSString::from_str("password"),
    ];
    let values: [Retained<AnyObject>; 3] = [origin, username, password.expose()]
        .map(|v| NSString::from_str(v).into_super().into_super());
    let arguments: Retained<NSDictionary<NSString, AnyObject>> =
        NSDictionary::from_retained_objects(&[&*keys[0], &*keys[1], &*keys[2]], &values);
    let body = NSString::from_str(&format!("{FIELDS_JS}{FILL_JS}"));
    // SAFETY: WebKit call on the main thread; no completion handler is needed.
    unsafe {
        let world = WKContentWorld::worldWithName(&NSString::from_str(WORLD), mtm);
        view.webview()
            .callAsyncJavaScript_arguments_inFrame_inContentWorld_completionHandler(
                &body,
                Some(&arguments),
                None,
                &world,
                None,
            );
    }
    Ok(())
}

#[link(name = "LocalAuthentication", kind = "framework")]
unsafe extern "C" {}

/// `LAPolicyDeviceOwnerAuthentication`: Touch ID, Watch or the Mac's password.
const DEVICE_OWNER: isize = 2;

/// Ask the user to confirm it is them. The answer arrives as `Ev::Authenticated`; a Mac that
/// cannot ask answers "no".
pub fn authenticate(reason: &str, token: u64, tx: EventLoopProxy<Ev>) {
    let refuse = |tx: &EventLoopProxy<Ev>| {
        let _ = tx.send_event(Ev::Authenticated { token, ok: false });
    };
    let Some(class) = AnyClass::get(c"LAContext") else {
        refuse(&tx);
        return;
    };
    // SAFETY: `+new` returns an owned, initialized LAContext.
    let context: Option<Retained<AnyObject>> = unsafe { msg_send![class, new] };
    let Some(context) = context else {
        refuse(&tx);
        return;
    };
    let reason = NSString::from_str(reason);
    // The block keeps the context alive until it has answered.
    let keep = context.clone();
    let reply = RcBlock::new(move |ok: Bool, _error: *mut NSError| {
        let _keep = &keep;
        let _ = tx.send_event(Ev::Authenticated {
            token,
            ok: ok.as_bool(),
        });
    });
    // SAFETY: documented LAContext method; the policy is a valid `LAPolicy` and the reply block
    // has the documented signature.
    unsafe {
        let _: () = msg_send![
            &*context,
            evaluatePolicy: DEVICE_OWNER,
            localizedReason: &*reason,
            reply: &*reply
        ];
    }
}

/// Copy a password, marked so that clipboard managers do not keep it.
pub fn copy_secret(secret: &Secret) -> Result<(), String> {
    MainThreadMarker::new().ok_or_else(|| "not on main thread".to_owned())?;
    let class = AnyClass::get(c"NSPasteboard").ok_or_else(|| "NSPasteboard missing".to_owned())?;
    let value = NSString::from_str(secret.expose());
    let plain = NSString::from_str("public.utf8-plain-text");
    let concealed = NSString::from_str("org.nspasteboard.ConcealedType");
    let empty = NSString::from_str("");
    // SAFETY: standard NSPasteboard calls on the main thread.
    unsafe {
        let board: Retained<AnyObject> = msg_send![class, generalPasteboard];
        let _: isize = msg_send![&*board, clearContents];
        let ok: bool = msg_send![&*board, setString: &*value, forType: &*plain];
        let _: bool = msg_send![&*board, setString: &*empty, forType: &*concealed];
        if !ok {
            return Err("could not write to the clipboard".into());
        }
    }
    Ok(())
}
