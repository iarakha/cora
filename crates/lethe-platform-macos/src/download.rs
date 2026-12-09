//! Ordinary WebKit downloads via Wry's public callbacks.
#![forbid(unsafe_code)]

use std::{
    cell::RefCell,
    collections::HashMap,
    fs, io,
    path::{Path, PathBuf},
    rc::Rc,
    sync::Mutex,
};
use wry::WebViewBuilder;

/// Where new downloads go and whether to ask first (FR-SET-11). Set by the app from
/// `settings.toml` at start-up and after every change; read on the main thread per download.
#[derive(Debug, Clone, Default)]
pub struct DownloadConfig {
    /// Absolute folder. `None` falls back to `~/Downloads`.
    pub directory: Option<PathBuf>,
    pub ask_each_time: bool,
}

static CONFIG: Mutex<DownloadConfig> = Mutex::new(DownloadConfig {
    directory: None,
    ask_each_time: false,
});

pub fn set_download_config(config: DownloadConfig) {
    if let Ok(mut guard) = CONFIG.lock() {
        *guard = config;
    }
}

fn current_config() -> DownloadConfig {
    CONFIG.lock().map(|g| g.clone()).unwrap_or_default()
}

fn default_directory() -> Option<PathBuf> {
    std::env::var_os("HOME").map(|home| PathBuf::from(home).join("Downloads"))
}

/// Native folder picker. `None` when the person cancels.
pub fn choose_folder(start: Option<&Path>) -> Option<PathBuf> {
    let mut dialog = rfd::FileDialog::new().set_title("Choose download folder");
    if let Some(dir) = start.filter(|d| d.is_dir()) {
        dialog = dialog.set_directory(dir);
    }
    dialog.pick_folder()
}

/// Native save panel for "ask each time". `None` when the person cancels.
fn choose_save_path(dir: Option<&Path>, suggested: &str) -> Option<PathBuf> {
    let mut dialog = rfd::FileDialog::new()
        .set_title("Save download")
        .set_file_name(suggested);
    if let Some(dir) = dir.filter(|d| d.is_dir()) {
        dialog = dialog.set_directory(dir);
    }
    dialog.save_file()
}

#[derive(Debug, Clone)]
pub enum DownloadEvent {
    Started {
        url: String,
        path: PathBuf,
    },
    Rejected {
        url: String,
        reason: String,
    },
    /// The person dismissed the save dialog ("ask each time"); nothing was written.
    Cancelled {
        url: String,
    },
    Completed {
        url: String,
        /// Selected destination if known, not proof that a file exists on failure.
        path: Option<PathBuf>,
        success: bool,
    },
}

/// Install only on the normal content view. Let WebKit write/quarantine the file.
pub(crate) fn with_downloads<'a>(
    builder: WebViewBuilder<'a>,
    emit: impl Fn(DownloadEvent) + 'static,
) -> WebViewBuilder<'a> {
    let pending = Rc::new(RefCell::new(Pending::default()));
    let started = pending.clone();
    let emit_started = Rc::new(emit);
    let emit_completed = emit_started.clone();
    builder
        .with_download_started_handler(move |url, destination| {
            let config = current_config();
            let mut dir = config.directory.or_else(default_directory);
            let mut suggested = destination.clone();
            if config.ask_each_time {
                let name = destination
                    .file_name()
                    .and_then(|n| n.to_str())
                    .unwrap_or("download")
                    .to_owned();
                match choose_save_path(dir.as_deref(), &name) {
                    Some(chosen) => {
                        dir = chosen.parent().map(Path::to_path_buf);
                        suggested = chosen;
                    }
                    None => {
                        emit_started(DownloadEvent::Cancelled { url });
                        return false;
                    }
                }
            }
            let result = started.borrow_mut().start(dir.as_deref(), &url, &suggested);
            match result {
                Ok(path) => {
                    *destination = path.clone();
                    emit_started(DownloadEvent::Started { url, path });
                    true
                }
                Err(error) => {
                    emit_started(DownloadEvent::Rejected {
                        url,
                        reason: error.to_string(),
                    });
                    false
                }
            }
        })
        .with_download_completed_handler(move |url, native_path, success| {
            let selected_path = pending.borrow_mut().finish(&url);
            emit_completed(DownloadEvent::Completed {
                url,
                path: native_path.or(selected_path),
                success,
            });
        })
}

#[derive(Default)]
struct Pending {
    by_url: HashMap<String, Flight>,
}

#[derive(Default)]
struct Flight {
    paths: Vec<PathBuf>,
    remaining: usize,
}

impl Pending {
    fn start(&mut self, dir: Option<&Path>, url: &str, suggested: &Path) -> io::Result<PathBuf> {
        let dir = dir.filter(|dir| dir.is_absolute()).ok_or_else(|| {
            io::Error::new(io::ErrorKind::NotFound, "no absolute Downloads directory")
        })?;
        let (Some(parent), Some(leaf)) = (dir.parent(), dir.file_name()) else {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "invalid Downloads path",
            ));
        };
        let dir = parent.canonicalize()?.join(leaf);
        if !fs::symlink_metadata(&dir)?.is_dir() {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "Downloads is not a directory",
            ));
        }
        if dir.to_str().is_none() {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "Downloads path is not UTF-8",
            ));
        }
        let name = suggested
            .file_name()
            .and_then(|name| name.to_str())
            .filter(|name| {
                !name.trim().is_empty()
                    && !name
                        .chars()
                        .any(|c| c.is_control() || matches!(c, ':' | '\\'))
            })
            .unwrap_or("download");
        let (stem, extension) = name
            .rsplit_once('.')
            .filter(|(stem, _)| !stem.is_empty())
            .unwrap_or((name, ""));
        let dot = if extension.is_empty() { "" } else { "." };
        // WKDownload requires a nonexistent path and uses no-overwrite when it writes.
        // Reserve names only in memory; don't create placeholders or touch quarantine.
        for n in 0..1000 {
            let path = if n == 0 {
                dir.join(name)
            } else {
                dir.join(format!("{stem} ({n}){dot}{extension}"))
            };
            if self
                .by_url
                .values()
                .flat_map(|flight| &flight.paths)
                .any(|reserved| reserved == &path)
            {
                continue;
            }
            match fs::symlink_metadata(&path) {
                Ok(_) => continue,
                Err(e) if e.kind() == io::ErrorKind::NotFound => {
                    let flight = self.by_url.entry(url.into()).or_default();
                    flight.paths.push(path.clone());
                    flight.remaining += 1;
                    return Ok(path);
                }
                Err(e) => return Err(e),
            }
        }
        Err(io::Error::new(
            io::ErrorKind::AlreadyExists,
            "no free download filename",
        ))
    }

    fn finish(&mut self, url: &str) -> Option<PathBuf> {
        let flight = self.by_url.get_mut(url)?;
        flight.remaining -= 1;
        if flight.remaining != 0 {
            return None;
        }
        let mut paths = self.by_url.remove(url)?.paths;
        // ponytail: Wry/macOS provides neither a destination nor a download ID.
        // Don't assume FIFO for overlapping same-URL transfers. Use native IDs if needed.
        if paths.len() == 1 { paths.pop() } else { None }
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;
    use std::os::unix::fs::{DirBuilderExt, symlink};
    use std::sync::atomic::{AtomicU64, Ordering};
    use std::time::{SystemTime, UNIX_EPOCH};

    static TEST_DIR_SEQ: AtomicU64 = AtomicU64::new(0);

    struct TestDir(PathBuf);

    impl TestDir {
        fn new() -> Self {
            let seq = TEST_DIR_SEQ.fetch_add(1, Ordering::Relaxed);
            let nonce = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos();
            let path = std::env::temp_dir().join(format!(
                "lethe-download-{}-{nonce}-{seq}",
                std::process::id()
            ));
            fs::DirBuilder::new().mode(0o700).create(&path).unwrap();
            Self(path.canonicalize().unwrap())
        }
    }

    impl Drop for TestDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn rejects_missing_relative_or_symlinked_download_directories() {
        let dir = TestDir::new();
        let link = dir.0.join("redirected");
        symlink(&dir.0, &link).unwrap();
        let mut pending = Pending::default();
        for target in [
            None,
            Some(Path::new(".")),
            Some(link.as_path()),
            Some(dir.0.join("missing").as_path()),
        ] {
            assert!(pending.start(target, "url", Path::new("target")).is_err());
        }
        assert_eq!(pending.finish("url"), None);
    }

    #[test]
    fn unsafe_suggested_filename_falls_back_to_download() {
        let dir = TestDir::new();
        for name in ["/", "..", "bad\\leaf", "bad:leaf", "bad\0leaf"] {
            let mut pending = Pending::default();
            let path = pending.start(Some(&dir.0), "url", Path::new(name)).unwrap();
            assert_eq!(path, dir.0.join("download"));
        }
    }

    #[test]
    fn completion_recovers_unique_path_and_releases_reservation() {
        let dir = TestDir::new();
        let mut pending = Pending::default();
        let url = "https://example.test/report";
        let name = Path::new("report.pdf");
        let path = pending.start(Some(&dir.0), url, name).unwrap();
        let next = pending.start(Some(&dir.0), "other-url", name).unwrap();
        assert_eq!(next, dir.0.join("report (1).pdf"));
        assert_eq!(pending.finish(url), Some(path.clone()));
        assert_eq!(pending.finish(url), None);
        assert_eq!(pending.start(Some(&dir.0), url, name).unwrap(), path);
    }

    #[test]
    fn overlapping_same_url_does_not_guess_completion_order() {
        let dir = TestDir::new();
        let mut pending = Pending::default();
        let url = "same-url";
        let name = Path::new("report.pdf");
        let first = pending.start(Some(&dir.0), url, name).unwrap();
        assert_ne!(pending.start(Some(&dir.0), url, name).unwrap(), first);
        assert_eq!(pending.finish(url), None);
        assert_eq!(
            pending.start(Some(&dir.0), "other-url", name).unwrap(),
            dir.0.join("report (2).pdf")
        );
        assert_eq!(pending.finish(url), None);
        assert_eq!(pending.start(Some(&dir.0), url, name).unwrap(), first);
    }

    #[test]
    fn selects_free_path_below_downloads_without_touching_existing_entries() {
        let dir = TestDir::new();
        fs::write(dir.0.join("report.pdf"), b"original").unwrap();
        symlink("missing", dir.0.join("report (1).pdf")).unwrap();
        let mut pending = Pending::default();
        let path = pending
            .start(
                Some(&dir.0),
                "https://example.test/report",
                Path::new("/outside/../report.pdf"),
            )
            .unwrap();
        assert_eq!(path, dir.0.join("report (2).pdf"));
        assert!(!path.exists()); // WKDownload requires a nonexistent destination.
        assert_eq!(fs::read(dir.0.join("report.pdf")).unwrap(), b"original");
        assert_eq!(
            fs::read_link(dir.0.join("report (1).pdf")).unwrap(),
            Path::new("missing")
        );
    }
}
