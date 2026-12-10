//! Transfers on WebKit's own `WKDownload` (FR-DL-01, FR-DL-02): progress, pause, resume, cancel.
//!
//! Pausing is WebKit's cancel, which hands back resume data and leaves the partial file. A
//! download is identified by an id that survives pause and resume.

use crate::{
    Ev,
    download::{self, DownloadEvent, Pending},
};
use block2::{DynBlock, RcBlock};
use objc2::{
    DefinedClass, MainThreadMarker, MainThreadOnly, define_class, msg_send, rc::Retained,
    runtime::ProtocolObject,
};
use objc2_foundation::{
    NSData, NSDate, NSError, NSObject, NSObjectProtocol, NSProgress, NSRunLoop, NSString, NSURL,
    NSURLRequest, NSURLResponse,
};
use objc2_web_kit::{WKDownload, WKDownloadDelegate, WKWebView};
use std::{
    cell::{Cell, RefCell},
    collections::HashMap,
    path::PathBuf,
    ptr::NonNull,
    rc::Rc,
    sync::atomic::{AtomicU64, Ordering},
    time::{Duration, Instant},
};
use tao::event_loop::EventLoopProxy;

/// (id, resume data) of the downloads stopped at quit.
pub(crate) type Suspended = Vec<(u64, Option<Vec<u8>>)>;

static NEXT_ID: AtomicU64 = AtomicU64::new(1);

struct Active {
    download: Retained<WKDownload>,
    delegate: Retained<LetheDownloadDelegate>,
}

thread_local! {
    static ACTIVE: RefCell<HashMap<u64, Active>> = RefCell::default();
    /// File names promised to running downloads, so two never pick the same one.
    static NAMES: RefCell<Pending> = RefCell::default();
}

pub(crate) struct Ivars {
    id: u64,
    private: bool,
    tx: EventLoopProxy<Ev>,
    url: RefCell<String>,
    path: RefCell<Option<PathBuf>>,
    /// Set when Lethe itself stops the transfer, so the failure that follows is ignored.
    stopping: Cell<bool>,
}

define_class!(
    // SAFETY: `NSObject` subclass without `Drop`.
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "LetheDownloadDelegate"]
    #[ivars = Ivars]
    pub(crate) struct LetheDownloadDelegate;

    unsafe impl NSObjectProtocol for LetheDownloadDelegate {}

    unsafe impl WKDownloadDelegate for LetheDownloadDelegate {
        #[unsafe(method(download:decideDestinationUsingResponse:suggestedFilename:completionHandler:))]
        fn decide_destination(
            &self,
            download: &WKDownload,
            _response: &NSURLResponse,
            suggested: &NSString,
            completion: &DynBlock<dyn Fn(*mut NSURL)>,
        ) {
            self.destination(download, &suggested.to_string(), completion);
        }

        #[unsafe(method(downloadDidFinish:))]
        fn did_finish(&self, _download: &WKDownload) {
            self.end(None);
        }

        #[unsafe(method(download:didFailWithError:resumeData:))]
        fn did_fail(&self, _download: &WKDownload, error: &NSError, _resume: Option<&NSData>) {
            if !self.ivars().stopping.get() {
                self.end(Some(error.localizedDescription().to_string()));
            }
        }
    }
);

impl LetheDownloadDelegate {
    fn destination(
        &self,
        download: &WKDownload,
        suggested: &str,
        completion: &DynBlock<dyn Fn(*mut NSURL)>,
    ) {
        let ivars = self.ivars();
        // SAFETY: plain getters on the download WebKit passed in.
        let url = unsafe { download.originalRequest() }
            .and_then(|r| r.URL())
            .and_then(|u| u.absoluteString())
            .map(|s| s.to_string())
            .unwrap_or_default();
        *ivars.url.borrow_mut() = url.clone();
        let preset = ivars.path.borrow().clone();
        let chosen = match preset {
            Some(path) => Ok(Some(path)),
            None => NAMES
                .with(|names| download::destination(&mut names.borrow_mut(), ivars.id, suggested)),
        };
        match chosen {
            Ok(Some(path)) => {
                let Some(text) = path.to_str() else {
                    return completion.call((std::ptr::null_mut(),));
                };
                *ivars.path.borrow_mut() = Some(path.clone());
                let target = NSURL::fileURLWithPath(&NSString::from_str(text));
                let _ = ivars.tx.send_event(Ev::Download(DownloadEvent::Started {
                    id: ivars.id,
                    url,
                    path,
                    private: ivars.private,
                }));
                completion.call((Retained::as_ptr(&target).cast_mut(),));
            }
            Ok(None) => {
                ivars.stopping.set(true);
                completion.call((std::ptr::null_mut(),));
                forget(ivars.id);
            }
            Err(error) => {
                ivars.stopping.set(true);
                let _ = ivars.tx.send_event(Ev::Download(DownloadEvent::Rejected {
                    url,
                    reason: error.to_string(),
                    private: ivars.private,
                }));
                completion.call((std::ptr::null_mut(),));
                forget(ivars.id);
            }
        }
    }

    fn end(&self, error: Option<String>) {
        let ivars = self.ivars();
        let _ = ivars.tx.send_event(Ev::Download(DownloadEvent::Finished {
            id: ivars.id,
            path: ivars.path.borrow().clone(),
            error,
        }));
        forget(ivars.id);
    }
}

fn forget(id: u64) {
    NAMES.with(|names| names.borrow_mut().finish(&id.to_string()));
    // Dropped outside the borrow: releasing a download may call back into this module.
    let gone = ACTIVE.with(|active| active.borrow_mut().remove(&id));
    drop(gone);
}

fn register(
    download: &WKDownload,
    id: u64,
    private: bool,
    path: Option<PathBuf>,
    tx: EventLoopProxy<Ev>,
) {
    let Some(mtm) = MainThreadMarker::new() else {
        return;
    };
    let this = LetheDownloadDelegate::alloc(mtm).set_ivars(Ivars {
        id,
        private,
        tx,
        url: RefCell::default(),
        path: RefCell::new(path),
        stopping: Cell::new(false),
    });
    // SAFETY: initializing a freshly allocated `NSObject` subclass on the main thread.
    let delegate: Retained<LetheDownloadDelegate> = unsafe { msg_send![super(this), init] };
    // SAFETY: the delegate is kept in `ACTIVE` for as long as the download runs.
    unsafe { download.setDelegate(Some(ProtocolObject::from_ref(&*delegate))) };
    // SAFETY: retaining the download WebKit handed over.
    let Some(download) = (unsafe { Retained::retain(std::ptr::from_ref(download).cast_mut()) })
    else {
        return;
    };
    ACTIVE.with(|active| {
        active
            .borrow_mut()
            .insert(id, Active { download, delegate });
    });
}

/// A page turned into a download. `private` comes from the view's data store.
pub(crate) fn adopt(web_view: &WKWebView, download: &WKDownload, tx: EventLoopProxy<Ev>) {
    // SAFETY: plain getters on the main thread.
    let private = unsafe { !web_view.configuration().websiteDataStore().isPersistent() };
    let id = NEXT_ID.fetch_add(1, Ordering::Relaxed);
    register(download, id, private, None, tx);
}

/// An id for a download the app starts or restarts itself.
pub(crate) fn new_id() -> u64 {
    NEXT_ID.fetch_add(1, Ordering::Relaxed)
}

fn take(id: u64) -> Option<(Retained<WKDownload>, Retained<LetheDownloadDelegate>)> {
    ACTIVE.with(|active| {
        active
            .borrow()
            .get(&id)
            .map(|a| (a.download.clone(), a.delegate.clone()))
    })
}

fn data_bytes(data: *mut NSData) -> Option<Vec<u8>> {
    // SAFETY: WebKit passes nil or a valid `NSData` for the duration of the block.
    let bytes = unsafe { data.as_ref() }?.to_vec();
    (!bytes.is_empty()).then_some(bytes)
}

/// Stop and keep what was received; `Paused` follows with the resume data.
pub(crate) fn pause(id: u64) -> bool {
    let Some((download, delegate)) = take(id) else {
        return false;
    };
    delegate.ivars().stopping.set(true);
    let block = RcBlock::new(move |data: *mut NSData| {
        let ivars = delegate.ivars();
        let _ = ivars.tx.send_event(Ev::Download(DownloadEvent::Paused {
            id,
            resume: data_bytes(data),
        }));
        forget(id);
    });
    // SAFETY: main thread; WebKit copies the block.
    unsafe { download.cancel(Some(&block)) };
    true
}

/// Stop and delete the partial file. `path` covers a download that is paused.
pub(crate) fn cancel(id: Option<u64>, path: Option<PathBuf>) {
    let running = id.and_then(|id| take(id).map(|found| (id, found)));
    match running {
        Some((id, (download, delegate))) => {
            delegate.ivars().stopping.set(true);
            let path = delegate.ivars().path.borrow().clone().or(path);
            let block = RcBlock::new(move |_data: *mut NSData| {
                remove_partial(path.as_deref());
                forget(id);
            });
            // SAFETY: main thread; WebKit copies the block.
            unsafe { download.cancel(Some(&block)) };
        }
        None => remove_partial(path.as_deref()),
    }
}

/// Only ever called with a file Lethe chose for this download, which did not exist before it.
fn remove_partial(path: Option<&std::path::Path>) {
    if let Some(path) = path.filter(|p| p.is_file())
        && let Err(e) = std::fs::remove_file(path)
    {
        tracing::warn!(%e, "partial download not removed");
    }
}

/// Continue from `resume`, or start again from `url` when there is nothing to continue from.
pub(crate) fn resume(
    web_view: &WKWebView,
    id: u64,
    url: &str,
    path: Option<PathBuf>,
    resume: Option<&[u8]>,
    tx: EventLoopProxy<Ev>,
) -> bool {
    // SAFETY: plain getters on the main thread.
    let private = unsafe { !web_view.configuration().websiteDataStore().isPersistent() };
    let started = Rc::new(Cell::new(false));
    let done = {
        let url = url.to_owned();
        let started = started.clone();
        let path = path.clone();
        RcBlock::new(move |download: NonNull<WKDownload>| {
            started.set(true);
            // SAFETY: WebKit passes a valid download to its completion handler.
            let download = unsafe { download.as_ref() };
            register(download, id, private, path.clone(), tx.clone());
            if let Some((_, delegate)) = take(id) {
                *delegate.ivars().url.borrow_mut() = url.clone();
            }
        })
    };
    match resume {
        Some(bytes) if path.as_deref().is_some_and(std::path::Path::is_file) => {
            let data = NSData::with_bytes(bytes);
            // SAFETY: main thread; WebKit copies the block.
            unsafe {
                web_view.resumeDownloadFromResumeData_completionHandler(&data, &done);
            }
        }
        _ => {
            let Some(target) = NSURL::URLWithString(&NSString::from_str(url)) else {
                return false;
            };
            remove_partial(path.as_deref());
            let request = NSURLRequest::requestWithURL(&target);
            // SAFETY: main thread; WebKit copies the block.
            unsafe { web_view.startDownloadUsingRequest_completionHandler(&request, &done) };
        }
    }
    true
}

/// (id, received, total) of every running download.
pub(crate) fn progress() -> Vec<(u64, u64, Option<u64>)> {
    ACTIVE.with(|active| {
        active
            .borrow()
            .iter()
            .map(|(id, a)| {
                // SAFETY: `WKDownload` reports its progress through `NSProgressReporting`.
                let progress: Retained<NSProgress> = unsafe { msg_send![&*a.download, progress] };
                let total = u64::try_from(progress.totalUnitCount())
                    .ok()
                    .filter(|t| *t > 0);
                (
                    *id,
                    u64::try_from(progress.completedUnitCount()).unwrap_or(0),
                    total,
                )
            })
            .collect()
    })
}

/// At quit: stop every download and wait briefly for the resume data.
pub(crate) fn suspend_all(wait: Duration) -> Suspended {
    let running: Vec<_> = ACTIVE.with(|active| {
        active
            .borrow()
            .iter()
            .map(|(id, a)| (*id, a.download.clone(), a.delegate.clone()))
            .collect()
    });
    let expected = running.len();
    let out: Rc<RefCell<Suspended>> = Rc::default();
    for (id, download, delegate) in running {
        delegate.ivars().stopping.set(true);
        let out = out.clone();
        let block = RcBlock::new(move |data: *mut NSData| {
            out.borrow_mut().push((id, data_bytes(data)));
        });
        // SAFETY: main thread; WebKit copies the block.
        unsafe { download.cancel(Some(&block)) };
    }
    let deadline = Instant::now() + wait;
    while out.borrow().len() < expected && Instant::now() < deadline {
        NSRunLoop::currentRunLoop().runUntilDate(&NSDate::dateWithTimeIntervalSinceNow(0.05));
    }
    out.take()
}
