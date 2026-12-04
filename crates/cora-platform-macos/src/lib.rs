//! wry/WKWebView host. The only crate allowed to use unsafe (docs/03 7.1), with SAFETY notes.
// ponytail: S1 needs no unsafe; add #![allow(unsafe_code)] here once objc2 is needed.
use tao::{
    dpi::{LogicalPosition, LogicalSize},
    window::Window,
};
use wry::{Rect, WebView, WebViewBuilder};

pub const SIDEBAR_W: f64 = 260.0;

const CHROME_HTML: &str = r#"<!doctype html><meta charset=utf-8><style>
body{margin:0;font:13px -apple-system,sans-serif;background:#f3f3f5;color:#222}
input{box-sizing:border-box;width:calc(100% - 16px);margin:8px;padding:6px 8px;border:1px solid #ccc;border-radius:6px}
.t{padding:8px 12px;margin:2px 8px;border-radius:6px}.a{background:#dde}</style>
<input value="https://example.com"><div class="t a">Example Domain</div>
<div class="t">Tab two</div><div class="t">Tab three</div>"#;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("webview: {0}")]
    Wry(#[from] wry::Error),
}

pub struct Views {
    sidebar: WebView,
    content: WebView,
}

fn rect(x: f64, w: f64, h: f64) -> Rect {
    Rect {
        position: LogicalPosition::new(x, 0.0).into(),
        size: LogicalSize::new(w, h).into(),
    }
}

impl Views {
    pub fn new(window: &Window, url: &str) -> Result<Self, Error> {
        let s = window.inner_size().to_logical::<f64>(window.scale_factor());
        let sidebar = WebViewBuilder::new()
            .with_bounds(rect(0.0, SIDEBAR_W, s.height))
            .with_html(CHROME_HTML)
            .build_as_child(window)?;
        let content = WebViewBuilder::new()
            .with_bounds(rect(SIDEBAR_W, (s.width - SIDEBAR_W).max(0.0), s.height))
            .with_url(url)
            .build_as_child(window)?;
        Ok(Self { sidebar, content })
    }

    pub fn resize(&self, window: &Window) -> Result<(), Error> {
        let s = window.inner_size().to_logical::<f64>(window.scale_factor());
        self.sidebar.set_bounds(rect(0.0, SIDEBAR_W, s.height))?;
        self.content
            .set_bounds(rect(SIDEBAR_W, (s.width - SIDEBAR_W).max(0.0), s.height))?;
        Ok(())
    }
}
