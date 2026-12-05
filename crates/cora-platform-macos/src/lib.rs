//! wry/WKWebView host. The only crate allowed to use unsafe (docs/03 7.1), with SAFETY notes.
// ponytail: S1 needs no unsafe; add #![allow(unsafe_code)] here once objc2 is needed.
use std::{borrow::Cow, time::Instant};
use tao::{
    dpi::{LogicalPosition, LogicalSize},
    event_loop::EventLoopProxy,
    window::Window,
};
use wry::{
    PageLoadEvent, Rect, WebView, WebViewBuilder,
    http::{Response, header::CONTENT_TYPE},
};

pub const SIDEBAR_W: f64 = 260.0;

// ponytail: embedded string; swap for rust-embed/include_dir when chrome has real assets.
const CHROME_HTML: &str = r#"<!doctype html><meta charset=utf-8><style>
body{margin:0;font:13px -apple-system,sans-serif;background:#f3f3f5;color:#222}
input{box-sizing:border-box;width:calc(100% - 16px);margin:8px;padding:6px 8px;border:1px solid #ccc;border-radius:6px}
.t{padding:8px 12px;margin:2px 8px;border-radius:6px}.a{background:#dde}</style>
<input value="https://example.com"><div class="t a">Example Domain</div>
<div class="t">Tab two</div><div class="t">Tab three</div>
<script>window.ipc.postMessage("chrome readyState=" + document.readyState + " href=" + location.href);
new PerformanceObserver(l=>{for(const e of l.getEntries())if(e.name==="first-contentful-paint")window.ipc.postMessage("chrome_paint fcp="+e.startTime)}).observe({type:"paint",buffered:true})</script>"#;

/// Sent to the app loop when a pane finished loading.
#[derive(Debug, Clone, Copy)]
pub enum Ev {
    Finished(Pane),
    /// Chrome page script ran and posted its ready IPC (not first paint).
    ChromeReady,
    /// WebKit first-contentful-paint of chrome page, ms since its navigation start (page-reported).
    ChromePaint(f64),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Pane {
    Sidebar,
    Content,
}

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("webview: {0}")]
    Wry(#[from] wry::Error),
}

pub struct Views {
    sidebar: WebView,
    content: Option<WebView>,
    url: String,
    t0: Instant,
    tx: EventLoopProxy<Ev>,
}

fn rect(x: f64, w: f64, h: f64) -> Rect {
    Rect {
        position: LogicalPosition::new(x, 0.0).into(),
        size: LogicalSize::new(w, h).into(),
    }
}

fn builder(
    name: &'static str,
    t0: Instant,
    tx: EventLoopProxy<Ev>,
    pane: Pane,
) -> WebViewBuilder<'static> {
    let ipc_tx = tx.clone();
    WebViewBuilder::new()
        .with_custom_protocol("cora".into(), |_id, req| {
            tracing::info!(uri = %req.uri(), "cora protocol request");
            let (status, body): (u16, Cow<'static, [u8]>) = if req.uri().path() == "/index.html" {
                (200, Cow::Borrowed(CHROME_HTML.as_bytes()))
            } else {
                (404, Cow::Borrowed(b"not found"))
            };
            Response::builder()
                .status(status)
                .header(CONTENT_TYPE, "text/html; charset=utf-8")
                .body(body)
                .unwrap_or_default()
        })
        .with_ipc_handler(move |req| {
            tracing::info!(pane = name, ms = t0.elapsed().as_millis() as u64, msg = %req.body(), "ipc");
            if pane == Pane::Sidebar && req.body().starts_with("chrome ") {
                let _ = ipc_tx.send_event(Ev::ChromeReady);
            }
            if pane == Pane::Sidebar
                && let Some(v) = req.body().strip_prefix("chrome_paint fcp=").and_then(|v| v.parse().ok())
            {
                let _ = ipc_tx.send_event(Ev::ChromePaint(v));
            }
        })
        .with_on_page_load_handler(move |ev, url| {
            let ms = t0.elapsed().as_millis() as u64;
            match ev {
                PageLoadEvent::Started => tracing::info!(pane = name, ms, %url, "page load Started"),
                PageLoadEvent::Finished => {
                    tracing::info!(pane = name, ms, %url, "page load Finished");
                    let _ = tx.send_event(Ev::Finished(pane));
                }
            }
        })
}

impl Views {
    /// `defer_content`: benchmark-only; content webview built later via `start_content`.
    pub fn new(
        window: &Window,
        url: &str,
        t0: Instant,
        tx: EventLoopProxy<Ev>,
        defer_content: bool,
    ) -> Result<Self, Error> {
        let s = window.inner_size().to_logical::<f64>(window.scale_factor());
        let sidebar = builder("sidebar", t0, tx.clone(), Pane::Sidebar)
            .with_bounds(rect(0.0, SIDEBAR_W, s.height))
            .with_url("cora://chrome/index.html")
            .build_as_child(window)?;
        let mut v = Self {
            sidebar,
            content: None,
            url: url.into(),
            t0,
            tx,
        };
        if !defer_content {
            v.start_content(window)?;
        }
        Ok(v)
    }

    /// Create content webview if absent (idempotent).
    pub fn start_content(&mut self, window: &Window) -> Result<(), Error> {
        if self.content.is_some() {
            return Ok(());
        }
        let s = window.inner_size().to_logical::<f64>(window.scale_factor());
        self.content = Some(
            builder("content", self.t0, self.tx.clone(), Pane::Content)
                .with_bounds(rect(SIDEBAR_W, (s.width - SIDEBAR_W).max(0.0), s.height))
                .with_url(&self.url)
                .build_as_child(window)?,
        );
        Ok(())
    }

    /// Result comes back through the pane's IPC handler.
    pub fn probe(&self, pane: Pane) -> Result<(), Error> {
        let js =
            r#"window.ipc.postMessage("probe title=" + document.title + " href=" + location.href)"#;
        match pane {
            Pane::Sidebar => self.sidebar.evaluate_script(js)?,
            Pane::Content => {
                if let Some(c) = &self.content {
                    c.evaluate_script(js)?
                }
            }
        }
        Ok(())
    }

    pub fn resize(&self, window: &Window) -> Result<(), Error> {
        let s = window.inner_size().to_logical::<f64>(window.scale_factor());
        let w = (s.width - SIDEBAR_W).max(0.0);
        tracing::info!(
            win_w = s.width,
            win_h = s.height,
            content_w = w,
            "resize: new bounds"
        );
        self.sidebar.set_bounds(rect(0.0, SIDEBAR_W, s.height))?;
        if let Some(c) = &self.content {
            c.set_bounds(rect(SIDEBAR_W, w, s.height))?;
        }
        Ok(())
    }
}
