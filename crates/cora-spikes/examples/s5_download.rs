//! S5 download delegate spike (docs/03 section 9).
//! Run: `cargo run -p cora-spikes --example s5_download`
//!
//! wry 0.58.2 exposes only started/completed handlers. To get progress, cancel (resume data)
//! and resume, this spike captures the WKDownload object by swapping the IMP of wry's
//! `WryDownloadDelegate` destination method (objc2 runtime FFI, no new deps).
#![cfg_attr(not(target_os = "macos"), allow(dead_code, unused_imports))]

#[cfg(not(target_os = "macos"))]
fn main() {
    println!("SPIKE S5 RESULT: FAIL not macOS");
    std::process::exit(1);
}

#[cfg(target_os = "macos")]
fn main() {
    std::process::exit(mac::run());
}

#[cfg(target_os = "macos")]
mod mac {
    use std::cell::RefCell;
    use std::ffi::c_void;
    use std::io::{Read, Write};
    use std::net::{TcpListener, TcpStream};
    use std::path::{Path, PathBuf};
    use std::process::Command;
    use std::ptr::NonNull;
    use std::rc::Rc;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::{Arc, Mutex};
    use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
    use std::{fs, thread};

    use block2::RcBlock;
    use objc2::ffi;
    use objc2::runtime::{AnyClass, AnyObject, Imp, Sel};
    use objc2::{msg_send, sel};
    use tao::event::{Event, StartCause};
    use tao::event_loop::{ControlFlow, EventLoop};
    use tao::window::WindowBuilder;
    use wry::{WebViewBuilder, WebViewExtMacOS};

    const SMALL_LEN: usize = 1234;
    const DUP_LEN: usize = 4096;
    const LARGE_LEN: usize = 50 * 1024 * 1024;
    const CHUNK: usize = 256 * 1024;
    const THROTTLE: Duration = Duration::from_millis(25); // ~50MB / 256K * 25ms ≈ 5 s minimum
    const CANCEL_AT_FRAC: f64 = 0.5;
    const PHASE_TIMEOUT: Duration = Duration::from_secs(60);
    /// Range starts the loopback server saw for /large.bin (resume proof).
    static RANGES: Mutex<Vec<usize>> = Mutex::new(Vec::new());

    fn base_dir() -> PathBuf {
        std::env::temp_dir().join("s5-downloads") // TMPDIR is scratch under Hermes
    }

    fn large_byte(i: usize) -> u8 {
        (i % 251) as u8
    }

    // ---------- loopback server ----------

    fn serve(mut s: TcpStream, dup_counter: Arc<AtomicUsize>) -> std::io::Result<()> {
        let mut head = Vec::new();
        let mut tmp = [0u8; 1024];
        while !head.windows(4).any(|w| w == b"\r\n\r\n") && head.len() < 16384 {
            let n = s.read(&mut tmp)?;
            if n == 0 {
                break;
            }
            head.extend_from_slice(&tmp[..n]);
        }
        let req = String::from_utf8_lossy(&head).to_string();
        let path = req.split_whitespace().nth(1).unwrap_or("/").to_string();
        let range_start = req
            .lines()
            .find_map(|l| {
                let l = l.trim();
                let (k, v) = l.split_once(':')?;
                k.trim()
                    .eq_ignore_ascii_case("range")
                    .then_some(v.trim())?
                    .strip_prefix("bytes=")
                    .and_then(|r| r.split('-').next())
                    .and_then(|n| n.trim().parse::<usize>().ok())
            })
            .unwrap_or(0);
        println!("[S5-srv] GET {path} range_start={range_start}");

        let attach = |name: &str| {
            format!(
                "Content-Type: application/octet-stream\r\nContent-Disposition: attachment; filename=\"{name}\"\r\n"
            )
        };
        match path.as_str() {
            p if p.starts_with("/go?f=") => {
                let f = &p["/go?f=".len()..];
                let html = format!(
                    "<!doctype html><meta charset=utf-8><a id=a href=\"{f}\" download>dl</a>\
                     <script>setTimeout(function(){{document.getElementById('a').click();}},200);</script>"
                );
                s.write_all(
                    format!("HTTP/1.1 200 OK\r\nContent-Type: text/html\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{html}", html.len())
                        .as_bytes(),
                )?;
            }
            "/small.txt" => {
                let body: Vec<u8> = (0..SMALL_LEN).map(|i| b'a' + (i % 26) as u8).collect();
                s.write_all(
                    format!(
                        "HTTP/1.1 200 OK\r\n{}Content-Length: {}\r\nConnection: close\r\n\r\n",
                        attach("small.txt"),
                        body.len()
                    )
                    .as_bytes(),
                )?;
                s.write_all(&body)?;
            }
            "/dup" => {
                let n = dup_counter.fetch_add(1, Ordering::SeqCst) + 1;
                let body: Vec<u8> = format!("dup-request-{n}\n")
                    .bytes()
                    .cycle()
                    .take(DUP_LEN)
                    .collect();
                s.write_all(
                    format!(
                        "HTTP/1.1 200 OK\r\n{}Content-Length: {}\r\nConnection: close\r\n\r\n",
                        attach("dup.txt"),
                        body.len()
                    )
                    .as_bytes(),
                )?;
                s.write_all(&body)?;
            }
            "/large.bin" => {
                if range_start >= LARGE_LEN {
                    return s.write_all(b"HTTP/1.1 416 Range Not Satisfiable\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
                }
                if let Ok(mut v) = RANGES.lock() {
                    v.push(range_start);
                }
                let start = range_start;
                let mut h = if start > 0 {
                    format!(
                        "HTTP/1.1 206 Partial Content\r\nContent-Range: bytes {start}-{}/{LARGE_LEN}\r\n",
                        LARGE_LEN - 1
                    )
                } else {
                    "HTTP/1.1 200 OK\r\n".to_string()
                };
                h.push_str(&attach("large.bin"));
                h.push_str(&format!("Accept-Ranges: bytes\r\nETag: \"s5-large-v1\"\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", LARGE_LEN - start));
                s.write_all(h.as_bytes())?;
                let mut off = start;
                while off < LARGE_LEN {
                    let end = (off + CHUNK).min(LARGE_LEN);
                    let chunk: Vec<u8> = (off..end).map(large_byte).collect();
                    if s.write_all(&chunk).is_err() {
                        break; // client went away (cancel)
                    }
                    off = end;
                    thread::sleep(THROTTLE);
                }
            }
            _ => s.write_all(
                b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
            )?,
        }
        Ok(())
    }

    fn start_server() -> anyhow::Result<u16> {
        let l = TcpListener::bind("127.0.0.1:0")?;
        let port = l.local_addr()?.port();
        let dup = Arc::new(AtomicUsize::new(0));
        thread::spawn(move || {
            for s in l.incoming().flatten() {
                let d = dup.clone();
                thread::spawn(move || {
                    let _ = serve(s, d);
                });
            }
        });
        Ok(port)
    }

    // ---------- wry handlers ----------

    #[derive(Default)]
    struct St {
        /// paths handed to WebKit, not yet completed
        reserved: Vec<PathBuf>,
        /// (url, chosen dest) in start order
        starts: Vec<(String, PathBuf)>,
        /// (url, ok, wry-provided path)
        completes: Vec<(String, bool, Option<PathBuf>)>,
        cancel_resume_len: Option<usize>,
        cancel_partial_size: Option<u64>,
        resume_data: Option<usize>, // retained NSData*
    }

    fn on_started(st: &Rc<RefCell<St>>, dir: &Path, url: String, dest: &mut PathBuf) -> bool {
        let wry_default = dest.display().to_string();
        let name = dest
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| "download.bin".into());
        let (stem, ext) = match name.rsplit_once('.') {
            Some((s, e)) if !s.is_empty() => (s.to_string(), format!(".{e}")),
            _ => (name.clone(), String::new()),
        };
        let mut cand = dir.join(&name);
        let mut n = 1;
        {
            let s = st.borrow();
            while cand.exists() || s.reserved.contains(&cand) {
                cand = dir.join(format!("{stem} ({n}){ext}"));
                n += 1;
            }
        }
        println!(
            "[S5] started url={url} wry_suggested={wry_default} chosen={}",
            cand.display()
        );
        *dest = cand.clone();
        let mut s = st.borrow_mut();
        s.reserved.push(cand.clone());
        s.starts.push((url, cand));
        true
    }

    fn on_completed(st: &Rc<RefCell<St>>, url: String, path: Option<PathBuf>, ok: bool) {
        println!("[S5] completed url={url} ok={ok} wry_path={path:?}");
        st.borrow_mut().completes.push((url, ok, path));
    }

    // ---------- WKDownload capture: swap IMP of WryDownloadDelegate destination method ----------

    static ORIG_IMP: AtomicUsize = AtomicUsize::new(0);
    static DOWNLOADS: Mutex<Vec<usize>> = Mutex::new(Vec::new()); // retained WKDownload*
    static WRY_DELEGATE: AtomicUsize = AtomicUsize::new(0); // retained WryDownloadDelegate*

    type PolicyFn = unsafe extern "C-unwind" fn(
        *mut AnyObject,
        Sel,
        *mut AnyObject,
        *mut AnyObject,
        *mut AnyObject,
        *mut c_void,
    );

    // SAFETY: signature matches the selector `download:decideDestinationUsingResponse:suggestedFilename:completionHandler:`.
    // We retain the WKDownload and delegate so they outlive the call, then forward to wry's original IMP.
    unsafe extern "C-unwind" fn hook_policy(
        this: *mut AnyObject,
        sel: Sel,
        download: *mut AnyObject,
        response: *mut AnyObject,
        filename: *mut AnyObject,
        handler: *mut c_void,
    ) {
        unsafe {
            let _: *mut AnyObject = msg_send![download, retain];
            let _: *mut AnyObject = msg_send![this, retain];
        }
        WRY_DELEGATE.store(this as usize, Ordering::SeqCst);
        println!("[S5] hook decideDestination fired download={:p}", download);
        if let Ok(mut v) = DOWNLOADS.lock() {
            v.push(download as usize);
        }
        let orig: PolicyFn =
            unsafe { std::mem::transmute::<usize, PolicyFn>(ORIG_IMP.load(Ordering::SeqCst)) };
        // SAFETY: forwarding the exact arguments WebKit gave us to the original IMP.
        unsafe { orig(this, sel, download, response, filename, handler) };
    }

    static NAV_ORIG_RESP: AtomicUsize = AtomicUsize::new(0);
    static NAV_ORIG_BECOME: AtomicUsize = AtomicUsize::new(0);
    static NAV_ORIG_ACT: AtomicUsize = AtomicUsize::new(0);

    // SAFETY: log-only wrapper; forwards WebKit's arguments unchanged to wry's original IMP.
    unsafe extern "C-unwind" fn hook_nav_action(
        this: *mut AnyObject,
        sel: Sel,
        wv: *mut AnyObject,
        act: *mut AnyObject,
        h: *mut c_void,
    ) {
        let dl: bool = unsafe { msg_send![act, shouldPerformDownload] };
        println!("[S5] hook navAction shouldPerformDownload={dl}");
        let orig: NavFn =
            unsafe { std::mem::transmute::<usize, NavFn>(NAV_ORIG_ACT.load(Ordering::SeqCst)) };
        unsafe { orig(this, sel, wv, act, h) };
    }

    type NavFn = unsafe extern "C-unwind" fn(
        *mut AnyObject,
        Sel,
        *mut AnyObject,
        *mut AnyObject,
        *mut c_void,
    );

    // SAFETY: forwards WebKit's own arguments unchanged to wry's original IMP; log only.
    unsafe extern "C-unwind" fn hook_nav_response(
        this: *mut AnyObject,
        sel: Sel,
        wv: *mut AnyObject,
        resp: *mut AnyObject,
        h: *mut c_void,
    ) {
        let mime: bool = unsafe { msg_send![resp, canShowMIMEType] };
        println!("[S5] hook navResponse canShowMIME={mime}");
        // Wrap WebKit's decision block so we log the policy wry returns (0 cancel, 1 allow, 2 download).
        let orig_blk = h as *const block2::Block<dyn Fn(isize)>;
        let wrapped = RcBlock::new(move |p: isize| {
            println!("[S5] navResponse decision policy={p}");
            // SAFETY: orig_blk is the block WebKit passed us, still alive during this callback.
            unsafe { (*orig_blk).call((p,)) };
        });
        let orig: NavFn =
            unsafe { std::mem::transmute::<usize, NavFn>(NAV_ORIG_RESP.load(Ordering::SeqCst)) };
        unsafe { orig(this, sel, wv, resp, &*wrapped as *const _ as *mut c_void) };
        std::mem::forget(wrapped);
    }

    // SAFETY: as above; `download` is the WKDownload WebKit created.
    unsafe extern "C-unwind" fn hook_nav_become(
        this: *mut AnyObject,
        sel: Sel,
        wv: *mut AnyObject,
        resp: *mut AnyObject,
        download: *mut c_void,
    ) {
        println!("[S5] hook didBecomeDownload download={download:?}");
        let orig: NavFn =
            unsafe { std::mem::transmute::<usize, NavFn>(NAV_ORIG_BECOME.load(Ordering::SeqCst)) };
        unsafe { orig(this, sel, wv, resp, download) };
    }

    fn swap_imp(cls: &AnyClass, s: Sel, orig_store: &AtomicUsize, new: Imp) -> anyhow::Result<()> {
        // SAFETY: valid class and selector; null checked.
        let m = unsafe { ffi::class_getInstanceMethod(cls, s) };
        anyhow::ensure!(!m.is_null(), "method {s:?} not found");
        // SAFETY: m non-null.
        let orig =
            unsafe { ffi::method_getImplementation(m) }.ok_or_else(|| anyhow::anyhow!("no IMP"))?;
        orig_store.store(orig as usize, Ordering::SeqCst);
        // SAFETY: spike-only IMP swap of a wry class method; forwards to the original.
        unsafe { ffi::method_setImplementation(m, new) };
        Ok(())
    }

    fn install_nav_hooks() -> anyhow::Result<()> {
        let mut nav: Option<&AnyClass> = None;
        for c in AnyClass::classes().iter() {
            if c.name().to_string_lossy().contains("WryNavigationDelegate") {
                nav = Some(c);
            }
        }
        let cls = nav.ok_or_else(|| anyhow::anyhow!("WryNavigationDelegate not found"))?;
        let r = sel!(webView:decidePolicyForNavigationResponse:decisionHandler:);
        let b = sel!(webView:navigationResponse:didBecomeDownload:);
        // SAFETY: fn pointers with matching C ABI; transmute to Imp is the standard objc IMP cast.
        let a = sel!(webView:decidePolicyForNavigationAction:decisionHandler:);
        swap_imp(cls, a, &NAV_ORIG_ACT, unsafe {
            std::mem::transmute::<NavFn, Imp>(hook_nav_action)
        })?;
        swap_imp(cls, r, &NAV_ORIG_RESP, unsafe {
            std::mem::transmute::<NavFn, Imp>(hook_nav_response)
        })?;
        swap_imp(cls, b, &NAV_ORIG_BECOME, unsafe {
            std::mem::transmute::<NavFn, Imp>(hook_nav_become)
        })?;
        println!(
            "[S5] nav hooks installed on {}",
            cls.name().to_string_lossy()
        );
        Ok(())
    }

    static FINISH_ORIG: AtomicUsize = AtomicUsize::new(0);
    static RESUME_URL: Mutex<Option<String>> = Mutex::new(None);
    thread_local! {
        static ST_TL: RefCell<Option<Rc<RefCell<St>>>> = const { RefCell::new(None) };
    }

    type FinishFn = unsafe extern "C-unwind" fn(*mut AnyObject, Sel, *mut AnyObject);

    // SAFETY: wraps wry's downloadDidFinish:. For a resume-data download originalRequest is nil and
    // wry's unwrap() aborts the process; report completion from the known resume URL instead.
    unsafe extern "C-unwind" fn hook_finish(
        this: *mut AnyObject,
        sel: Sel,
        download: *mut AnyObject,
    ) {
        let req: *mut AnyObject = unsafe { msg_send![download, originalRequest] };
        if req.is_null() {
            let url = RESUME_URL
                .lock()
                .ok()
                .and_then(|u| u.clone())
                .unwrap_or_default();
            println!(
                "[S5] downloadDidFinish with nil originalRequest (resume); reporting url={url}"
            );
            ST_TL.with(|c| {
                if let Some(st) = c.borrow().as_ref() {
                    on_completed(st, url, None, true);
                }
            });
            return;
        }
        let orig: FinishFn =
            unsafe { std::mem::transmute::<usize, FinishFn>(FINISH_ORIG.load(Ordering::SeqCst)) };
        unsafe { orig(this, sel, download) };
    }

    fn install_finish_hook(cls: &AnyClass) -> anyhow::Result<()> {
        let s = sel!(downloadDidFinish:);
        // SAFETY: valid class and selector; null checked.
        let m = unsafe { ffi::class_getInstanceMethod(cls, s) };
        anyhow::ensure!(!m.is_null(), "downloadDidFinish: not found");
        // SAFETY: m non-null.
        let orig =
            unsafe { ffi::method_getImplementation(m) }.ok_or_else(|| anyhow::anyhow!("no IMP"))?;
        FINISH_ORIG.store(orig as usize, Ordering::SeqCst);
        // SAFETY: FinishFn matches downloadDidFinish: (self, _cmd, download).
        let new: Imp = unsafe { std::mem::transmute::<FinishFn, Imp>(hook_finish) };
        // SAFETY: spike-only IMP swap; forwards to the original for non-resume downloads.
        unsafe { ffi::method_setImplementation(m, new) };
        Ok(())
    }

    fn install_hook() -> anyhow::Result<()> {
        let mut found: Option<&AnyClass> = AnyClass::get(c"WryDownloadDelegate");
        for c in AnyClass::classes().iter() {
            let n = c.name().to_string_lossy();
            if n.contains("Download") {
                println!("[S5] class candidate: {n}");
                if n.contains("WryDownloadDelegate") {
                    found = Some(c);
                }
            }
        }
        let cls = found.ok_or_else(|| {
            anyhow::anyhow!("WryDownloadDelegate class not found (see candidates above)")
        })?;
        let sel =
            sel!(download:decideDestinationUsingResponse:suggestedFilename:completionHandler:);
        // SAFETY: valid class and selector; result checked for null.
        let m = unsafe { ffi::class_getInstanceMethod(cls, sel) };
        anyhow::ensure!(!m.is_null(), "destination method not found");
        // SAFETY: m is non-null and valid.
        let orig = unsafe { ffi::method_getImplementation(m) }
            .ok_or_else(|| anyhow::anyhow!("no original IMP"))?;
        ORIG_IMP.store(orig as usize, Ordering::SeqCst);
        let new: Imp = unsafe { std::mem::transmute::<PolicyFn, Imp>(hook_policy) };
        // SAFETY: replacing one method IMP of a class we do not own; spike-only, restores nothing.
        unsafe { ffi::method_setImplementation(m, new) };
        println!(
            "[S5] download delegate class: {}",
            cls.name().to_string_lossy()
        );
        install_finish_hook(cls)?;
        Ok(())
    }

    fn progress_of(dl: usize) -> (f64, i64, i64) {
        // SAFETY: dl is a retained WKDownload*; `progress` is NSProgressReporting on WKDownload.
        unsafe {
            let p: *mut AnyObject = msg_send![dl as *mut AnyObject, progress];
            if p.is_null() {
                return (-1.0, -1, -1);
            }
            let f: f64 = msg_send![p, fractionCompleted];
            let c: i64 = msg_send![p, completedUnitCount];
            let t: i64 = msg_send![p, totalUnitCount];
            (f, c, t)
        }
    }

    // ---------- quarantine ----------

    fn quarantine_of(path: &Path) -> Option<String> {
        let out = Command::new("xattr")
            .arg("-p")
            .arg("com.apple.quarantine")
            .arg(path)
            .output()
            .ok()?;
        if out.status.success() {
            Some(String::from_utf8_lossy(&out.stdout).trim().to_string())
        } else {
            None
        }
    }

    fn set_quarantine(path: &Path) -> bool {
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        let val = format!("0083;{now:08x};Cora;");
        Command::new("xattr")
            .args(["-w", "com.apple.quarantine", &val])
            .arg(path)
            .status()
            .map(|s| s.success())
            .unwrap_or(false)
    }

    // ---------- driver ----------

    struct App {
        wv: wry::WebView,
        st: Rc<RefCell<St>>,
        port: u16,
        phase: u8,
        phase_t0: Instant,
        issued: bool,
        large_dl: Option<usize>,
        dl_base: usize,
        fracs: Vec<(f64, i64, i64)>,
        last_sample: Instant,
        cancel_frac: f64,
        resume_dl: Option<usize>,
        resume_completion: Rc<RefCell<Option<usize>>>,
        resume_issued_len: usize,
        exit_code: Option<i32>,
        dir: PathBuf,
    }

    impl App {
        fn go(&mut self, phase: u8) {
            self.phase = phase;
            self.phase_t0 = Instant::now();
            self.issued = false;
        }
        fn ncomplete(&self) -> usize {
            self.st.borrow().completes.len()
        }
        fn load(&mut self, path: &str) {
            let _ = self
                .wv
                .load_url(&format!("http://127.0.0.1:{}/go?f={path}", self.port));
        }
    }

    fn tick(a: &mut App) {
        if a.phase_t0.elapsed() > PHASE_TIMEOUT && a.phase < 6 {
            println!("[S5] phase {} timeout url={:?}", a.phase, a.wv.url());
            let wk = a.wv.webview();
            let loading: bool = unsafe { msg_send![&*wk, isLoading] };
            println!("[S5] webview isLoading={loading}");
            unsafe {
                let del: *mut AnyObject = msg_send![&*wk, navigationDelegate];
                let dn = if del.is_null() {
                    "nil".to_string()
                } else {
                    (*del).class().name().to_string_lossy().into_owned()
                };
                let sel_ok: bool = msg_send![del, respondsToSelector: sel!(webView:navigationResponse:didBecomeDownload:)];
                println!(
                    "[S5] webview navigationDelegate={dn} respondsTo didBecomeDownload={sel_ok}"
                );
            }
            a.exit_code = Some(finish(a, true));
            return;
        }
        match a.phase {
            0 => {
                if !a.issued {
                    a.issued = true;
                    a.load("/small.txt");
                }
                if a.ncomplete() >= 1 {
                    a.go(1);
                }
            }
            1 => {
                if !a.issued {
                    a.issued = true;
                    a.load("/dup");
                }
                if a.ncomplete() >= 2 {
                    a.go(2);
                }
            }
            2 => {
                if !a.issued {
                    a.issued = true;
                    a.load("/dup");
                }
                if a.ncomplete() >= 3 {
                    a.go(3);
                }
            }
            3 => {
                if !a.issued {
                    a.issued = true;
                    a.dl_base = DOWNLOADS.lock().map(|v| v.len()).unwrap_or(0);
                    a.load("/large.bin");
                }
                if a.large_dl.is_none() {
                    a.large_dl = DOWNLOADS
                        .lock()
                        .ok()
                        .and_then(|v| v.get(a.dl_base).copied());
                }
                let Some(dl) = a.large_dl else { return };
                if a.last_sample.elapsed() >= Duration::from_millis(300) {
                    a.last_sample = Instant::now();
                    let (f, c, t) = progress_of(dl);
                    let disk =
                        a.st.borrow()
                            .starts
                            .iter()
                            .rev()
                            .find(|(u, _)| u.ends_with("/large.bin"))
                            .map(|(_, p)| p.clone());
                    let size = disk.and_then(|p| fs::metadata(p).ok()).map(|m| m.len());
                    println!(
                        "[S5] progress fraction={f:.4} completed={c} total={t} disk_size={size:?}"
                    );
                    a.fracs.push((f, c, t));
                }
                let f = progress_of(dl).0;
                if f >= CANCEL_AT_FRAC {
                    a.cancel_frac = f;
                    println!("[S5] cancel requested at fraction={f:.4}");
                    let st = a.st.clone();
                    let blk = RcBlock::new(move |data: *mut AnyObject| {
                        let len: usize = if data.is_null() {
                            0
                        } else {
                            unsafe { msg_send![data, length] }
                        };
                        println!("[S5] cancel completion resume_data_len={len}");
                        let partial = st
                            .borrow()
                            .starts
                            .iter()
                            .rev()
                            .find(|(u, _)| u.ends_with("/large.bin"))
                            .and_then(|(_, p)| fs::metadata(p).ok())
                            .map(|m| m.len());
                        let mut s = st.borrow_mut();
                        s.cancel_resume_len = Some(len);
                        s.cancel_partial_size = partial;
                        println!("[S5] partial file size at cancel completion={partial:?}");
                        if len > 0 {
                            // SAFETY: retain NSData so it lives until resume is issued.
                            unsafe {
                                let _: *mut AnyObject = msg_send![data, retain];
                            }
                            s.resume_data = Some(data as usize);
                        }
                    });
                    // SAFETY: dl is a retained WKDownload; blk matches `cancel:(void(^)(NSData*))`.
                    unsafe {
                        let _: () = msg_send![dl as *mut AnyObject, cancel: &*blk];
                    }
                    a.go(4);
                }
            }
            4 => {
                // Cancel completion gives resume data but wry does not fire `completed` for it.
                let (cancel_done, has_data) = {
                    let s = a.st.borrow();
                    (s.cancel_resume_len.is_some(), s.resume_data.is_some())
                };
                if cancel_done {
                    if has_data {
                        a.go(5);
                    } else {
                        println!("[S5] no resume data; resume not attempted");
                        a.go(6);
                    }
                }
            }
            5 => {
                if !a.issued {
                    a.issued = true;
                    let data = a.st.borrow().resume_data.unwrap_or(0);
                    a.resume_issued_len = a.st.borrow().cancel_resume_len.unwrap_or(0);
                    let wk = a.wv.webview();
                    let wk_ptr: *const AnyObject = objc2::rc::Retained::as_ptr(&wk).cast();
                    let slot = a.resume_completion.clone();
                    if let Ok(mut u) = RESUME_URL.lock() {
                        *u = Some(format!("http://127.0.0.1:{}/large.bin", a.port));
                    }
                    let blk = RcBlock::new(move |dl: NonNull<AnyObject>| {
                        let dl = dl.as_ptr();
                        println!("[S5] resume completion download={dl:?}");
                        // SAFETY: WebKit hands us the new WKDownload; retain it and restore the wry delegate.
                        unsafe {
                            let _: *mut AnyObject = msg_send![dl, retain];
                            let d = WRY_DELEGATE.load(Ordering::SeqCst) as *mut AnyObject;
                            if !d.is_null() {
                                let _: () = msg_send![dl, setDelegate: d];
                            }
                        }
                        *slot.borrow_mut() = Some(dl as usize);
                    });
                    // SAFETY: data is a retained NSData from cancel; blk matches resume completion type.
                    unsafe {
                        let _: () = msg_send![wk_ptr, resumeDownloadFromResumeData: data as *mut AnyObject, completionHandler: &*blk];
                    }
                    println!(
                        "[S5] resume issued, resume_data_len={}",
                        a.resume_issued_len
                    );
                    std::mem::forget(blk);
                }
                if a.resume_dl.is_none() {
                    a.resume_dl = *a.resume_completion.borrow();
                    if let Some(dl) = a.resume_dl {
                        a.large_dl = Some(dl);
                        a.last_sample = Instant::now();
                    }
                }
                let resumed_done =
                    a.st.borrow()
                        .completes
                        .iter()
                        .any(|(u, ok, _)| u.ends_with("/large.bin") && *ok);
                if a.resume_dl.is_some()
                    && !resumed_done
                    && a.last_sample.elapsed() >= Duration::from_millis(300)
                {
                    a.last_sample = Instant::now();
                    let (f, c, t) = progress_of(a.resume_dl.unwrap_or(0));
                    println!("[S5] progress[resumed] fraction={f:.4} completed={c} total={t}");
                    a.fracs.push((f, c, t));
                }
                if a.st
                    .borrow()
                    .completes
                    .iter()
                    .any(|(u, ok, _)| u.ends_with("/large.bin") && *ok)
                {
                    a.go(6);
                }
            }
            6 => {
                a.exit_code = Some(finish(a, false));
            }
            _ => {}
        }
    }

    fn finish(a: &App, timed_out: bool) -> i32 {
        let s = a.st.borrow();
        let mut checks: Vec<(&str, bool, String)> = Vec::new();

        let small = s
            .starts
            .iter()
            .find(|(u, _)| u.ends_with("/small.txt"))
            .map(|(_, p)| p.clone());
        let dups: Vec<PathBuf> = s
            .starts
            .iter()
            .filter(|(u, _)| u.ends_with("/dup"))
            .map(|(_, p)| p.clone())
            .collect();
        let large_started = s.starts.iter().any(|(u, _)| u.ends_with("/large.bin"));
        checks.push((
            "start",
            small.is_some() && dups.len() == 2 && large_started,
            format!(
                "small={} dup_starts={} large_started={large_started}",
                small.is_some(),
                dups.len()
            ),
        ));

        let small_done = s
            .completes
            .iter()
            .any(|(u, ok, _)| u.ends_with("/small.txt") && *ok);
        let dup_done = s
            .completes
            .iter()
            .filter(|(u, ok, _)| u.ends_with("/dup") && *ok)
            .count();
        let _large_cancel_failed = s
            .completes
            .iter()
            .any(|(u, ok, _)| u.ends_with("/large.bin") && !*ok);
        let large_done = s
            .completes
            .iter()
            .any(|(u, ok, _)| u.ends_with("/large.bin") && *ok);
        checks.push((
            "complete",
            small_done && dup_done == 2,
            format!("small_ok={small_done} dup_ok={dup_done}/2"),
        ));

        let small_ok = small.as_ref().map(|p| check_small(p)).unwrap_or(false);
        checks.push(("content_small", small_ok, format!("{small:?}")));

        let d1 = dups.first().cloned();
        let d2 = dups.get(1).cloned();
        let d1_ok = d1.as_ref().map(|p| check_dup(p, 1)).unwrap_or(false);
        let d2_ok = d2.as_ref().map(|p| check_dup(p, 2)).unwrap_or(false);
        let n1 = d1
            .as_ref()
            .and_then(|p| p.file_name())
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        let n2 = d2
            .as_ref()
            .and_then(|p| p.file_name())
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        checks.push((
            "no_overwrite",
            d1_ok && d2_ok && d1 != d2,
            format!("names=[{n1}] [{n2}] req1_content={d1_ok} req2_content={d2_ok}"),
        ));

        let cancel_ok = s.cancel_resume_len.is_some_and(|l| l > 0)
            && s.cancel_partial_size
                .is_some_and(|sz| sz > 0 && sz < LARGE_LEN as u64);
        let partial_size = s.cancel_partial_size;
        checks.push(("cancel", cancel_ok, format!("cancel_at_frac={:.4} resume_data_len={:?} partial_file_size_at_cancel={partial_size:?}", a.cancel_frac, s.cancel_resume_len)));

        let ranges = RANGES.lock().map(|v| v.clone()).unwrap_or_default();
        let resumed_range = ranges.iter().copied().find(|r| *r > 0);
        checks.push((
            "resume_range",
            resumed_range.is_some_and(|r| r < LARGE_LEN) && ranges.first() == Some(&0),
            format!("server_range_starts={ranges:?} partial_at_cancel={partial_size:?}"),
        ));

        // Pause: report only what the runtime exposes; never claim support.
        let (pause_sel, resume_sel) = a.large_dl.map_or((false, false), |dl| unsafe {
            let o = dl as *mut AnyObject;
            let p: bool = msg_send![o, respondsToSelector: sel!(pause)];
            let r: bool = msg_send![o, respondsToSelector: sel!(resume)];
            (p, r)
        });
        println!(
            "[S5] callbacks: started={} completed={} progress_samples={} cancel_cb={} resume_cb={} wry_completed_path_none={}",
            s.starts.len(),
            s.completes.len(),
            a.fracs.len(),
            s.cancel_resume_len.is_some(),
            a.resume_dl.is_some(),
            s.completes.iter().all(|c| c.2.is_none())
        );
        println!(
            "[S5] pause probe (informational, not exercised): WKDownload responds pause={pause_sel} resume={resume_sel}; no public pause API, not claimed"
        );

        let progress_ok = a.fracs.len() >= 3
            && a.fracs.windows(2).all(|w| w[1].0 + 1e-9 >= w[0].0)
            && a.fracs.iter().any(|f| f.0 > 0.0 && f.0 < 1.0);
        checks.push((
            "progress",
            progress_ok,
            format!(
                "samples={} first={:?} last={:?}",
                a.fracs.len(),
                a.fracs.first(),
                a.fracs.last()
            ),
        ));

        let final_large = s
            .completes
            .iter()
            .rev()
            .find(|(u, ok, _)| u.ends_with("/large.bin") && *ok)
            .and_then(|_| {
                s.starts
                    .iter()
                    .rev()
                    .find(|(u, _)| u.ends_with("/large.bin"))
                    .map(|(_, p)| p.clone())
            });
        let large_ok = final_large
            .as_ref()
            .map(|p| check_large(p))
            .unwrap_or(false);
        checks.push((
            "resume_content",
            large_done && large_ok,
            format!("final={final_large:?} done={large_done}"),
        ));
        drop(s);

        // quarantine: check every completed file
        let mut targets: Vec<PathBuf> = Vec::new();
        {
            let s = a.st.borrow();
            targets.extend(
                s.starts
                    .iter()
                    .filter(|(u, _)| !u.ends_with("/large.bin"))
                    .map(|(_, p)| p.clone()),
            );
        }
        if let Some(p) = final_large.clone() {
            targets.push(p);
        }
        let mut native = 0;
        let mut set_by_us = 0;
        let mut failed = 0;
        for p in &targets {
            let before = quarantine_of(p);
            println!("[S5] quarantine before-set {} => {before:?}", p.display());
            if before.is_some() {
                native += 1;
            } else if set_quarantine(p) && quarantine_of(p).is_some() {
                set_by_us += 1;
            } else {
                failed += 1;
            }
        }
        checks.push((
            "quarantine",
            failed == 0 && !targets.is_empty(),
            format!(
                "targets={} native={native} set_by_us={set_by_us} failed={failed}",
                targets.len()
            ),
        ));

        let mut core_fail = timed_out;
        for (name, ok, detail) in &checks {
            println!(
                "[S5] check {name}: {} {detail}",
                if *ok { "PASS" } else { "FAIL" }
            );
            if !*ok && *name != "quarantine" && *name != "cancel" {
                core_fail = true;
            }
        }
        let verdict_line = if core_fail {
            "FAIL core download check failed (see [S5] check lines)".to_string()
        } else {
            let mut gaps = Vec::new();
            if !checks.iter().any(|c| c.0 == "cancel" && c.1) {
                gaps.push("cancel not proven");
            }
            if set_by_us > 0 {
                gaps.push("quarantine not set by WebKit, set by spike via xattr -w");
            }
            gaps.push("pause unsupported in public API; cancel+resume-data used");
            gaps.push("completed path None on macOS; path from started handler");
            format!("start/complete/no-overwrite pass; {}", gaps.join("; "))
        };
        // Pause is not in wry/WKDownload public API (docs/03 2.1.1), so the spike is never a full PASS.
        let verdict = if core_fail { "FAIL" } else { "PARTIAL" };
        println!("SPIKE S5 RESULT: {verdict} {verdict_line}");
        if core_fail { 1 } else { 0 }
    }

    fn check_small(p: &Path) -> bool {
        fs::read(p)
            .map(|b| {
                b.len() == SMALL_LEN
                    && b.iter()
                        .enumerate()
                        .all(|(i, c)| *c == b'a' + (i % 26) as u8)
            })
            .unwrap_or(false)
    }
    fn check_dup(p: &Path, n: usize) -> bool {
        let want = format!("dup-request-{n}\n");
        fs::read(p)
            .map(|b| b.len() == DUP_LEN && b.starts_with(want.as_bytes()))
            .unwrap_or(false)
    }
    fn check_large(p: &Path) -> bool {
        fs::read(p)
            .map(|b| b.len() == LARGE_LEN && b.iter().enumerate().all(|(i, c)| *c == large_byte(i)))
            .unwrap_or(false)
    }

    // ---------- entry ----------

    pub fn run() -> i32 {
        match run_inner() {
            Ok(code) => code,
            Err(e) => {
                println!("SPIKE S5 RESULT: FAIL setup error: {e:#}");
                1
            }
        }
    }

    fn run_inner() -> anyhow::Result<i32> {
        let dir = base_dir().join(format!("run-{}", std::process::id()));
        fs::create_dir_all(&dir)?;
        let port = start_server()?;
        println!("[S5] server 127.0.0.1:{port} dir={}", dir.display());

        let event_loop = EventLoop::new();
        let window = WindowBuilder::new()
            .with_title("S5 download")
            .build(&event_loop)?;
        let st = Rc::new(RefCell::new(St::default()));
        let (st_s, st_c, dir_s) = (st.clone(), st.clone(), dir.clone());
        ST_TL.with(|c| *c.borrow_mut() = Some(st.clone()));
        let wv = WebViewBuilder::new()
            .with_url("about:blank")
            .with_download_started_handler(move |url, dest| on_started(&st_s, &dir_s, url, dest))
            .with_download_completed_handler(move |url, path, ok| {
                on_completed(&st_c, url, path, ok)
            })
            .build(&window)?;
        install_hook()?;
        install_nav_hooks()?;

        let mut app = App {
            wv,
            st,
            port,
            phase: 0,
            phase_t0: Instant::now(),
            issued: false,
            large_dl: None,
            dl_base: 0,
            fracs: Vec::new(),
            last_sample: Instant::now(),
            cancel_frac: 0.0,
            resume_dl: None,
            resume_completion: Rc::new(RefCell::new(None)),
            resume_issued_len: 0,
            exit_code: None,
            dir,
        };
        let _ = &app.dir;
        event_loop.run(move |event, _, flow| {
            let _keep_window = &window;
            *flow = ControlFlow::WaitUntil(Instant::now() + Duration::from_millis(100));
            if let Event::NewEvents(StartCause::Init | StartCause::ResumeTimeReached { .. }) = event
            {
                tick(&mut app);
                if let Some(code) = app.exit_code {
                    std::process::exit(code);
                }
            }
        });
    }
}
