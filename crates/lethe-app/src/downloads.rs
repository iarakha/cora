//! The download list (FR-DL-01..04, FR-SEC-06): running transfers, pause and resume, and what
//! happens to them at quit.
//!
//! A list id is the store row (positive) or, for a private window, a negative number that only
//! exists in memory. A transfer id belongs to the platform layer.

use crate::{App, handlers};
use lethe_core::ipc::{DownloadProgressView, Event, ToastLevel};
use lethe_platform_macos::{DownloadEvent, download_progress, new_download_id, suspend_downloads};
use lethe_store::{DownloadEntry, DownloadState};
use std::{
    cell::RefCell,
    collections::HashMap,
    path::{Path, PathBuf},
    rc::Rc,
    time::Duration,
};
use tao::window::WindowId;

/// Marks a paused download that has nothing to continue from.
pub(crate) const WILL_RESTART: &str = "restart";

/// Downloads of private windows, shared with those windows so they can list them.
pub(crate) type PrivateList = Rc<RefCell<Vec<DownloadEntry>>>;

#[derive(Default)]
pub(crate) struct Downloads {
    /// Transfer id to list id.
    running: HashMap<u64, i64>,
    pub(crate) private: PrivateList,
    private_resume: HashMap<i64, Vec<u8>>,
    last_private_id: i64,
    /// Where resume data of normal downloads is kept (the profile folder).
    resume_dir: PathBuf,
}

impl Downloads {
    pub(crate) fn new(profile_dir: &Path) -> Self {
        Self {
            resume_dir: profile_dir.join("resume"),
            ..Self::default()
        }
    }

    pub(crate) fn any_running(&self) -> bool {
        !self.running.is_empty()
    }

    fn transfer_of(&self, id: i64) -> Option<u64> {
        self.running
            .iter()
            .find_map(|(transfer, list)| (*list == id).then_some(*transfer))
    }

    fn resume_file(&self, id: i64) -> PathBuf {
        self.resume_dir.join(format!("{id}.bin"))
    }

    fn keep_resume(&mut self, id: i64, data: &[u8]) -> bool {
        if id < 0 {
            self.private_resume.insert(id, data.to_vec());
            return true;
        }
        let write = std::fs::create_dir_all(&self.resume_dir)
            .and_then(|()| std::fs::write(self.resume_file(id), data));
        write
            .map_err(|e| tracing::warn!(%e, "resume data not saved"))
            .is_ok()
    }

    fn take_resume(&mut self, id: i64) -> Option<Vec<u8>> {
        if id < 0 {
            return self.private_resume.remove(&id);
        }
        let file = self.resume_file(id);
        let data = std::fs::read(&file).ok()?;
        let _ = std::fs::remove_file(file);
        Some(data)
    }
}

fn file_name(path: &Path) -> String {
    path.file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("download")
        .to_owned()
}

impl App {
    fn download_entry(&self, id: i64) -> Option<DownloadEntry> {
        if id < 0 {
            let list = self.downloads.private.borrow();
            return list.iter().find(|d| d.id == id).cloned();
        }
        self.store
            .as_ref()?
            .list_downloads()
            .ok()?
            .into_iter()
            .find(|d| d.id == id)
    }

    fn set_download_state(&self, id: i64, state: DownloadState, note: Option<&str>) {
        if id < 0 {
            if let Some(entry) = self
                .downloads
                .private
                .borrow_mut()
                .iter_mut()
                .find(|d| d.id == id)
            {
                entry.state = state;
                entry.error = note.map(str::to_owned);
            }
        } else if let Some(store) = &self.store
            && let Err(e) = store.set_download_state(id, state, note)
        {
            tracing::warn!(%e, "download state not saved");
        }
    }

    pub(crate) fn refresh_download_lists(&self) {
        for win in self.windows.values() {
            handlers::push_downloads(win, self.store.as_ref());
        }
    }

    /// A toast in every window that may know about this download.
    fn download_toast(
        &self,
        private: bool,
        level: ToastLevel,
        message: &str,
        detail: Option<&str>,
    ) {
        for win in self.windows.values().filter(|w| w.private || !private) {
            win.push_event(&Event::Toast {
                level,
                message: message.to_owned(),
                detail: detail.map(str::to_owned),
            });
        }
    }

    pub(crate) fn handle_download_event(&mut self, event: DownloadEvent) {
        match event {
            DownloadEvent::Started {
                id,
                url,
                path,
                private,
            } => {
                let target = path.to_string_lossy().into_owned();
                let name = file_name(&path);
                if let Some(list) = self.downloads.running.get(&id).copied() {
                    // A restart: same entry, possibly another file name.
                    if list < 0 {
                        if let Some(entry) = self
                            .downloads
                            .private
                            .borrow_mut()
                            .iter_mut()
                            .find(|d| d.id == list)
                        {
                            entry.target_path = target;
                            entry.filename = name;
                        }
                    } else if let Some(store) = &self.store {
                        let _ = store.set_download_target(list, &target, &name);
                    }
                } else if private {
                    self.downloads.last_private_id -= 1;
                    let list = self.downloads.last_private_id;
                    self.downloads.private.borrow_mut().insert(
                        0,
                        DownloadEntry {
                            id: list,
                            source_url: url,
                            target_path: target,
                            filename: name,
                            total_bytes: None,
                            received_bytes: 0,
                            state: DownloadState::Active,
                            error: None,
                            started_at: lethe_core::archive::now_ms(),
                            finished_at: None,
                        },
                    );
                    self.downloads.running.insert(id, list);
                } else if let Some(store) = &self.store
                    && let Ok(list) = store.record_download_started(&url, &target, &name)
                {
                    self.downloads.running.insert(id, list);
                }
            }
            DownloadEvent::Rejected {
                url,
                reason,
                private,
            } => {
                if !private && let Some(store) = &self.store {
                    let _ = store.record_download_rejected(&url, "download", &reason);
                }
                self.download_toast(private, ToastLevel::Error, "Download failed", Some(&reason));
            }
            DownloadEvent::Finished { id, path, error } => {
                let Some(list) = self.downloads.running.remove(&id) else {
                    return;
                };
                let success = error.is_none();
                let path = path.map(|p| p.to_string_lossy().into_owned());
                let state = if success {
                    DownloadState::Completed
                } else {
                    DownloadState::Failed
                };
                if list < 0 {
                    self.set_download_state(list, state, error.as_deref());
                } else if let Some(store) = &self.store {
                    let _ = store.finish_download(list, state, path.as_deref(), error.as_deref());
                }
                if !success {
                    self.download_toast(
                        list < 0,
                        ToastLevel::Error,
                        "Download failed",
                        error.as_deref(),
                    );
                } else if self.settings.downloads.notify_on_complete {
                    self.download_toast(
                        list < 0,
                        ToastLevel::Success,
                        "Download complete",
                        path.as_deref(),
                    );
                }
            }
            DownloadEvent::Paused { id, resume } => {
                let Some(list) = self.downloads.running.remove(&id) else {
                    return;
                };
                let kept = resume.is_some_and(|data| self.downloads.keep_resume(list, &data));
                self.set_download_state(
                    list,
                    DownloadState::Paused,
                    (!kept).then_some(WILL_RESTART),
                );
            }
        }
        self.refresh_download_lists();
    }

    pub(crate) fn pause_download(&mut self, wid: WindowId, id: i64) {
        if let Some(transfer) = self.downloads.transfer_of(id)
            && let Some(win) = self.windows.get(&wid)
        {
            win.views.pause_download(transfer);
        }
    }

    /// Resume a paused download, or start a failed or cancelled one again.
    pub(crate) fn resume_download(&mut self, wid: WindowId, id: i64) {
        let Some(entry) = self.download_entry(id) else {
            return;
        };
        if matches!(
            entry.state,
            DownloadState::Active | DownloadState::Completed
        ) {
            return;
        }
        let paused = entry.state == DownloadState::Paused;
        let data = self.downloads.take_resume(id);
        // Only a paused download keeps its file; a retry picks a free name and deletes nothing.
        let path =
            (paused && !entry.target_path.is_empty()).then(|| PathBuf::from(&entry.target_path));
        let transfer = new_download_id();
        self.downloads.running.insert(transfer, id);
        let started = self.windows.get(&wid).is_some_and(|win| {
            win.views
                .resume_download(transfer, &entry.source_url, path, data.as_deref())
        });
        if started {
            self.set_download_state(id, DownloadState::Active, None);
        } else {
            self.downloads.running.remove(&transfer);
            if let Some(data) = data {
                self.downloads.keep_resume(id, &data);
            }
            self.download_toast(
                id < 0,
                ToastLevel::Error,
                "Open a web page first, then try the download again",
                None,
            );
        }
        self.refresh_download_lists();
    }

    /// Stop an unfinished download and delete its partial file. A finished one is left alone.
    pub(crate) fn cancel_download(&mut self, wid: WindowId, id: i64) {
        let Some(entry) = self.download_entry(id) else {
            return;
        };
        if !matches!(entry.state, DownloadState::Active | DownloadState::Paused) {
            return;
        }
        let transfer = self.downloads.transfer_of(id);
        if let Some(transfer) = transfer {
            self.downloads.running.remove(&transfer);
        }
        if let Some(win) = self.windows.get(&wid) {
            let path = (!entry.target_path.is_empty()).then(|| PathBuf::from(&entry.target_path));
            win.views.cancel_download(transfer, path);
        }
        let _ = self.downloads.take_resume(id);
        if id < 0 {
            self.set_download_state(id, DownloadState::Cancelled, None);
        } else if let Some(store) = &self.store {
            let _ = store.finish_download(id, DownloadState::Cancelled, None, None);
        }
        self.refresh_download_lists();
    }

    /// Copy the received sizes into the list while something is running.
    pub(crate) fn poll_downloads(&mut self) {
        let mut normal = Vec::new();
        let mut private = Vec::new();
        for (transfer, received, total) in download_progress() {
            let Some(id) = self.downloads.running.get(&transfer).copied() else {
                continue;
            };
            let received = i64::try_from(received).unwrap_or(i64::MAX);
            let total = total.and_then(|t| i64::try_from(t).ok());
            let view = DownloadProgressView {
                id,
                received_bytes: received,
                total_bytes: total,
            };
            if id < 0 {
                if let Some(entry) = self
                    .downloads
                    .private
                    .borrow_mut()
                    .iter_mut()
                    .find(|d| d.id == id)
                {
                    entry.received_bytes = received;
                    entry.total_bytes = total;
                }
                private.push(view);
            } else {
                if let Some(store) = &self.store {
                    let _ = store.update_download_progress(id, received, total);
                }
                normal.push(view);
            }
        }
        for win in self.windows.values() {
            let mut items = normal.clone();
            if win.private {
                items.extend(private.iter().cloned());
            }
            if !items.is_empty() {
                win.push_event(&Event::DownloadProgress { items });
            }
        }
    }

    /// Unfinished private downloads, which stop with the last private window.
    pub(crate) fn unfinished_private_downloads(&self) -> usize {
        self.downloads
            .private
            .borrow()
            .iter()
            .filter(|d| matches!(d.state, DownloadState::Active | DownloadState::Paused))
            .count()
    }

    /// The last private window closed: stop its downloads and forget the list.
    pub(crate) fn drop_private_downloads(&mut self, wid: WindowId) {
        let ids: Vec<i64> = self
            .downloads
            .private
            .borrow()
            .iter()
            .map(|d| d.id)
            .collect();
        for id in ids {
            self.cancel_download(wid, id);
        }
        self.downloads.private.borrow_mut().clear();
        self.downloads.private_resume.clear();
    }

    /// At quit: normal downloads become paused with their resume data; private ones are dropped.
    pub(crate) fn suspend_downloads_for_quit(&mut self) {
        if !self.downloads.any_running() {
            return;
        }
        for (transfer, resume) in suspend_downloads(Duration::from_millis(1500)) {
            let Some(id) = self.downloads.running.remove(&transfer) else {
                continue;
            };
            if id < 0 {
                if let Some(entry) = self.download_entry(id) {
                    // The transfer is already stopped; this removes the partial file.
                    let path = PathBuf::from(entry.target_path);
                    if path.is_file()
                        && let Err(e) = std::fs::remove_file(path)
                    {
                        tracing::warn!(%e, "partial private download not removed");
                    }
                }
                continue;
            }
            let kept = resume.is_some_and(|data| self.downloads.keep_resume(id, &data));
            self.set_download_state(id, DownloadState::Paused, (!kept).then_some(WILL_RESTART));
        }
    }
}
