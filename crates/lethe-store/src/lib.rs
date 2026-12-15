//! SQLite store (docs/03 ADR-003): sessions, history, bookmarks, downloads, permissions, zoom, search engines, favorites.
#![forbid(unsafe_code)]

pub mod archive;
pub mod bookmarks;
pub mod downloads;
pub mod history;
pub mod import;
pub mod site_data;

use std::path::Path;

use rusqlite::{Connection, params};

pub use archive::ArchivedTab;
pub use bookmarks::{Bookmark, BookmarkFolder};
pub use downloads::{DownloadEntry, DownloadState};
pub use history::{ClearRange, HistoryEntry, now_epoch_ms};
pub use site_data::{
    FavoriteTile, PermissionDecision, PermissionKind, SearchEngine, SitePermissionRow,
};

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("sqlite: {0}")]
    Sqlite(#[from] rusqlite::Error),
    #[error("integrity_check failed: {0}")]
    Integrity(String),
    #[error("unsupported schema version {0}")]
    Version(i64),
    #[error("invalid input: {0}")]
    InvalidInput(String),
    #[error("file: {0}")]
    Io(#[from] std::io::Error),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SessionTab {
    pub id: i64,
    pub url: String,
    pub title: String,
    pub pinned: bool,
    pub position: i64,
    pub active: bool,
    /// Opaque WKWebView interactionState [U, docs/03].
    pub interaction_state: Option<Vec<u8>>,
}

const MIGRATION_1: &str = "
CREATE TABLE session_tabs (
  position          INTEGER NOT NULL,
  pinned            INTEGER NOT NULL DEFAULT 0 CHECK (pinned IN (0,1)),
  is_active         INTEGER NOT NULL DEFAULT 0 CHECK (is_active IN (0,1)),
  url               TEXT    NOT NULL,
  title             TEXT    NOT NULL DEFAULT '',
  interaction_state BLOB,
  id                INTEGER NOT NULL UNIQUE,
  PRIMARY KEY (position)
);";

const MIGRATION_2: &str = "
CREATE TABLE IF NOT EXISTS history (
  id          INTEGER PRIMARY KEY,
  url         TEXT    NOT NULL CHECK (length(url) <= 2048),
  title       TEXT    NOT NULL DEFAULT '',
  visited_at  INTEGER NOT NULL,
  visit_count INTEGER NOT NULL DEFAULT 1 CHECK (visit_count >= 1)
);
CREATE INDEX IF NOT EXISTS history_visited ON history(visited_at DESC);
CREATE INDEX IF NOT EXISTS history_url ON history(url);

CREATE TABLE IF NOT EXISTS bookmark_folders (
  id         INTEGER PRIMARY KEY,
  name       TEXT    NOT NULL CHECK (length(name) BETWEEN 1 AND 200),
  parent_id  INTEGER REFERENCES bookmark_folders(id) ON DELETE CASCADE,
  position   INTEGER NOT NULL DEFAULT 0,
  created_at INTEGER NOT NULL
);

CREATE TABLE IF NOT EXISTS bookmarks (
  id         INTEGER PRIMARY KEY,
  folder_id  INTEGER REFERENCES bookmark_folders(id) ON DELETE SET NULL,
  title      TEXT    NOT NULL DEFAULT '',
  url        TEXT    NOT NULL CHECK (length(url) <= 2048),
  position   INTEGER NOT NULL DEFAULT 0,
  created_at INTEGER NOT NULL,
  updated_at INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS bookmarks_folder ON bookmarks(folder_id, position);

CREATE TABLE IF NOT EXISTS downloads (
  id             INTEGER PRIMARY KEY,
  source_url     TEXT    NOT NULL,
  target_path    TEXT    NOT NULL,
  filename       TEXT    NOT NULL,
  total_bytes    INTEGER,
  received_bytes INTEGER NOT NULL DEFAULT 0,
  state          TEXT    NOT NULL CHECK (state IN ('active','paused','completed','failed','cancelled')),
  error          TEXT,
  resume_data    BLOB,
  started_at     INTEGER NOT NULL,
  finished_at    INTEGER
);

CREATE TABLE IF NOT EXISTS site_permissions (
  origin     TEXT    NOT NULL,
  permission TEXT    NOT NULL CHECK (permission IN ('camera','microphone','location','notifications')),
  decision   TEXT    NOT NULL CHECK (decision IN ('ask','allow','block')),
  updated_at INTEGER NOT NULL,
  PRIMARY KEY (origin, permission)
);

CREATE TABLE IF NOT EXISTS site_zoom (
  origin TEXT PRIMARY KEY,
  zoom   REAL NOT NULL CHECK (zoom BETWEEN 0.25 AND 5.0)
);

CREATE TABLE IF NOT EXISTS search_engines (
  id           INTEGER PRIMARY KEY,
  name         TEXT    NOT NULL,
  keyword      TEXT    UNIQUE,
  url_template TEXT    NOT NULL CHECK (url_template LIKE 'https://%' AND instr(url_template, '{searchTerms}') > 0),
  is_default   INTEGER NOT NULL DEFAULT 0 CHECK (is_default IN (0,1))
);

CREATE TABLE IF NOT EXISTS favorites (
  id       INTEGER PRIMARY KEY,
  title    TEXT    NOT NULL,
  url      TEXT    NOT NULL,
  position INTEGER NOT NULL
);

CREATE TABLE IF NOT EXISTS content_block_exceptions (
  host TEXT PRIMARY KEY
);
";

const MIGRATION_3: &str = "
CREATE TABLE IF NOT EXISTS archived_tabs (
  id          INTEGER PRIMARY KEY,
  url         TEXT    NOT NULL,
  title       TEXT    NOT NULL DEFAULT '',
  archived_at INTEGER NOT NULL
);
CREATE TABLE IF NOT EXISTS session_activity (
  position       INTEGER PRIMARY KEY,
  last_active_ms INTEGER NOT NULL
);
";

const MIGRATION_4: &str = "
CREATE TABLE IF NOT EXISTS session_icons (
  position INTEGER PRIMARY KEY,
  icon     TEXT    NOT NULL
);
";

/// Small things the interface remembers per profile, such as which bookmark folders are open.
const MIGRATION_5: &str = "
CREATE TABLE IF NOT EXISTS ui_state (
  key   TEXT PRIMARY KEY,
  value TEXT NOT NULL
);
";

pub struct Store {
    conn: Connection,
}

impl Store {
    pub fn open(path: impl AsRef<Path>) -> Result<Self, Error> {
        let conn = Connection::open(path)?;
        conn.query_row("PRAGMA journal_mode=WAL", [], |_| Ok(()))?;
        conn.execute_batch("PRAGMA foreign_keys=ON; PRAGMA synchronous=FULL;")?;
        let mut v: i64 = conn.query_row("PRAGMA user_version", [], |r| r.get(0))?;
        if v == 0 {
            conn.execute_batch(&format!(
                "BEGIN; {MIGRATION_1} PRAGMA user_version=1; COMMIT;"
            ))?;
            v = 1;
        }
        if v == 1 {
            conn.execute_batch(&format!(
                "BEGIN; {MIGRATION_2} PRAGMA user_version=2; COMMIT;"
            ))?;
            v = 2;
        }
        if v == 2 {
            conn.execute_batch(&format!(
                "BEGIN; {MIGRATION_3} PRAGMA user_version=3; COMMIT;"
            ))?;
            v = 3;
        }
        if v == 3 {
            conn.execute_batch(&format!(
                "BEGIN; {MIGRATION_4} PRAGMA user_version=4; COMMIT;"
            ))?;
            v = 4;
        }
        if v == 4 {
            conn.execute_batch(&format!(
                "BEGIN; {MIGRATION_5} PRAGMA user_version=5; COMMIT;"
            ))?;
            v = 5;
        }
        if v != 5 {
            return Err(Error::Version(v));
        }
        bookmarks::ensure_default_folder(&conn)?;
        site_data::ensure_default_search_engines(&conn)?;
        Ok(Self { conn })
    }

    pub fn save_session(&mut self, tabs: &[SessionTab]) -> Result<(), Error> {
        let tx = self.conn.transaction()?;
        tx.execute("DELETE FROM session_tabs", [])?;
        {
            let mut st = tx.prepare(
                "INSERT INTO session_tabs (position,pinned,is_active,url,title,interaction_state,id)
                 VALUES (?,?,?,?,?,?,?)",
            )?;
            for t in tabs {
                st.execute(params![
                    t.position,
                    t.pinned,
                    t.active,
                    t.url,
                    t.title,
                    t.interaction_state,
                    t.id
                ])?;
            }
        }
        Ok(tx.commit()?)
    }

    pub fn load_session(&self) -> Result<Vec<SessionTab>, Error> {
        let mut st = self.conn.prepare(
            "SELECT id,url,title,pinned,position,is_active,interaction_state
             FROM session_tabs ORDER BY position",
        )?;
        let rows = st.query_map([], |r| {
            Ok(SessionTab {
                id: r.get(0)?,
                url: r.get(1)?,
                title: r.get(2)?,
                pinned: r.get(3)?,
                position: r.get(4)?,
                active: r.get(5)?,
                interaction_state: r.get(6)?,
            })
        })?;
        Ok(rows.collect::<Result<_, _>>()?)
    }

    /// Save the last-used clock (epoch ms) of each session tab, in session position order.
    pub fn save_session_activity(&self, last_active_ms: &[i64]) -> Result<(), Error> {
        archive::save_activity(&self.conn, last_active_ms)
    }

    pub fn load_session_activity(&self) -> Result<Vec<(i64, i64)>, Error> {
        archive::load_activity(&self.conn)
    }

    /// Save the site icon of each session tab that has one, by session position.
    pub fn save_session_icons(&self, icons: &[Option<String>]) -> Result<(), Error> {
        let tx = self.conn.unchecked_transaction()?;
        tx.execute("DELETE FROM session_icons", [])?;
        {
            let mut st = tx.prepare("INSERT INTO session_icons (position,icon) VALUES (?,?)")?;
            for (position, icon) in icons.iter().enumerate() {
                if let Some(icon) = icon {
                    st.execute(rusqlite::params![position as i64, icon])?;
                }
            }
        }
        Ok(tx.commit()?)
    }

    pub fn load_session_icons(&self) -> Result<Vec<(i64, String)>, Error> {
        let mut st = self
            .conn
            .prepare("SELECT position,icon FROM session_icons ORDER BY position")?;
        let rows = st.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?;
        Ok(rows.collect::<Result<_, _>>()?)
    }

    // Archived tabs (FR-TAB-16)
    pub fn archive_tab(&self, url: &str, title: &str, now_ms: i64) -> Result<i64, Error> {
        archive::archive_tab(&self.conn, url, title, now_ms)
    }

    pub fn list_archived_tabs(&self, query: &str, limit: usize) -> Result<Vec<ArchivedTab>, Error> {
        archive::list_archived(&self.conn, query, limit)
    }

    pub fn count_archived_tabs(&self) -> Result<i64, Error> {
        archive::count_archived(&self.conn)
    }

    pub fn take_archived_tab(&self, id: i64) -> Result<Option<ArchivedTab>, Error> {
        archive::take_archived(&self.conn, id)
    }

    pub fn integrity_check(&self) -> Result<(), Error> {
        let r: String = self
            .conn
            .query_row("PRAGMA integrity_check", [], |r| r.get(0))?;
        if r == "ok" {
            Ok(())
        } else {
            Err(Error::Integrity(r))
        }
    }

    // History (FR-HIS-01..03)
    /// Add visits read from another browser; returns how many addresses were new (FR-BKM-03).
    pub fn import_history(&mut self, visits: &[import::ImportedVisit]) -> Result<usize, Error> {
        import::add(&mut self.conn, visits)
    }

    pub fn record_visit(&self, url: &str, title: &str) -> Result<(), Error> {
        history::record_visit(&self.conn, url, title, now_epoch_ms())
    }

    pub fn query_history(&self, query: &str, limit: usize) -> Result<Vec<HistoryEntry>, Error> {
        history::query_history(&self.conn, query, limit)
    }

    pub fn delete_history_entry(&self, id: i64) -> Result<(), Error> {
        history::delete_entry(&self.conn, id)
    }

    pub fn clear_history(&self, range: ClearRange) -> Result<usize, Error> {
        history::clear_range(&self.conn, range, now_epoch_ms())
    }

    // Bookmarks (FR-BKM-01..03)
    pub fn list_bookmark_folders(&self) -> Result<Vec<BookmarkFolder>, Error> {
        bookmarks::list_folders(&self.conn)
    }

    pub fn create_bookmark_folder(&self, name: &str) -> Result<i64, Error> {
        bookmarks::create_folder(&self.conn, name)
    }

    /// The folder for bookmarks that have none; its contents are the top level of the tree.
    pub fn default_bookmark_folder(&self) -> Result<i64, Error> {
        bookmarks::ensure_default_folder(&self.conn)
    }

    pub fn create_bookmark_folder_in(&self, parent: Option<i64>, name: &str) -> Result<i64, Error> {
        bookmarks::create_folder_in(&self.conn, parent, name)
    }

    pub fn bookmark_folder_for_path(&self, path: &[String]) -> Result<Option<i64>, Error> {
        bookmarks::folder_for_path(&self.conn, path)
    }

    pub fn rename_bookmark_folder(&self, id: i64, name: &str) -> Result<(), Error> {
        bookmarks::rename_folder(&self.conn, id, name)
    }

    pub fn rename_bookmark(&self, id: i64, title: &str) -> Result<(), Error> {
        bookmarks::rename_bookmark(&self.conn, id, title)
    }

    pub fn delete_bookmark_folder(&self, id: i64) -> Result<(), Error> {
        bookmarks::delete_folder(&self.conn, id)
    }

    pub fn move_bookmark_folder(
        &self,
        id: i64,
        parent: Option<i64>,
        before: Option<i64>,
    ) -> Result<(), Error> {
        bookmarks::move_folder(&self.conn, id, parent, before)
    }

    pub fn move_bookmark(&self, id: i64, folder: i64, before: Option<i64>) -> Result<(), Error> {
        bookmarks::move_bookmark(&self.conn, id, folder, before)
    }

    pub fn prune_empty_bookmark_folders(&self, folders: &[i64]) -> Result<(), Error> {
        bookmarks::prune_empty_folders(&self.conn, folders)
    }

    pub fn remove_empty_bookmark_folders(&self) -> Result<usize, Error> {
        bookmarks::remove_empty_folders(&self.conn)
    }

    /// The names from the top level down to `folder`.
    pub fn bookmark_folder_path(&self, folder: i64) -> Result<Vec<String>, Error> {
        let folders = self.list_bookmark_folders()?;
        let mut path = Vec::new();
        let mut next = Some(folder);
        while let Some(id) = next
            && let Some(f) = folders.iter().find(|f| f.id == id)
            && path.len() <= folders.len()
        {
            path.push(f.name.clone());
            next = f.parent_id;
        }
        path.reverse();
        Ok(path)
    }

    pub fn ui_state(&self, key: &str) -> Option<String> {
        self.conn
            .query_row("SELECT value FROM ui_state WHERE key = ?1", [key], |r| {
                r.get(0)
            })
            .ok()
    }

    pub fn set_ui_state(&self, key: &str, value: &str) -> Result<(), Error> {
        self.conn.execute(
            "INSERT INTO ui_state (key, value) VALUES (?1, ?2)
             ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            [key, value],
        )?;
        Ok(())
    }

    pub fn find_bookmark_by_url(&self, url: &str) -> Result<Option<Bookmark>, Error> {
        bookmarks::find_by_url(&self.conn, url)
    }

    pub fn save_bookmark(
        &self,
        url: &str,
        title: &str,
        folder_id: Option<i64>,
    ) -> Result<Bookmark, Error> {
        bookmarks::save_bookmark(&self.conn, url, title, folder_id)
    }

    pub fn update_bookmark(
        &self,
        id: i64,
        title: &str,
        url: &str,
        folder_id: Option<i64>,
    ) -> Result<(), Error> {
        bookmarks::update_bookmark(&self.conn, id, title, url, folder_id)
    }

    /// Copy every bookmark, with its folder, into another store (new profile, FR-SET-10).
    /// Returns how many bookmarks were copied. The source is not changed.
    pub fn copy_bookmarks_to(&self, other: &Store) -> Result<usize, Error> {
        let mut copied = 0;
        for b in self.list_bookmarks(None, "")? {
            let path = match b.folder_id {
                Some(id) => self.bookmark_folder_path(id)?,
                None => Vec::new(),
            };
            let folder = other.bookmark_folder_for_path(&path)?;
            other.save_bookmark(&b.url, &b.title, folder)?;
            copied += 1;
        }
        Ok(copied)
    }

    pub fn remove_bookmark(&self, id: i64) -> Result<(), Error> {
        bookmarks::remove_bookmark(&self.conn, id)
    }

    pub fn remove_bookmark_by_url(&self, url: &str) -> Result<(), Error> {
        bookmarks::remove_by_url(&self.conn, url)
    }

    pub fn list_bookmarks(
        &self,
        folder_id: Option<i64>,
        query: &str,
    ) -> Result<Vec<Bookmark>, Error> {
        bookmarks::list_bookmarks(&self.conn, folder_id, query)
    }

    // Downloads (FR-DL-01..03)
    pub fn record_download_started(
        &self,
        source_url: &str,
        target_path: &str,
        filename: &str,
    ) -> Result<i64, Error> {
        downloads::record_started(&self.conn, source_url, target_path, filename)
    }

    pub fn record_download_rejected(
        &self,
        source_url: &str,
        filename: &str,
        reason: &str,
    ) -> Result<i64, Error> {
        downloads::record_failed_rejection(&self.conn, source_url, filename, reason)
    }

    pub fn update_download_progress(
        &self,
        id: i64,
        received_bytes: i64,
        total_bytes: Option<i64>,
    ) -> Result<(), Error> {
        downloads::update_progress(&self.conn, id, received_bytes, total_bytes)
    }

    pub fn finish_download(
        &self,
        id: i64,
        state: DownloadState,
        target_path: Option<&str>,
        error: Option<&str>,
    ) -> Result<(), Error> {
        downloads::mark_finished(&self.conn, id, state, target_path, error)
    }

    pub fn set_download_state(
        &self,
        id: i64,
        state: DownloadState,
        note: Option<&str>,
    ) -> Result<(), Error> {
        downloads::set_state(&self.conn, id, state, note)
    }

    pub fn set_download_target(&self, id: i64, path: &str, filename: &str) -> Result<(), Error> {
        downloads::set_target(&self.conn, id, path, filename)
    }

    pub fn pause_interrupted_downloads(&self, note: &str) -> Result<(), Error> {
        downloads::pause_interrupted(&self.conn, note)
    }

    pub fn list_downloads(&self) -> Result<Vec<DownloadEntry>, Error> {
        downloads::list_downloads(&self.conn)
    }

    pub fn clear_completed_downloads(&self) -> Result<(), Error> {
        downloads::clear_completed(&self.conn)
    }

    pub fn purge_finished_downloads_before(&self, cutoff_ms: i64) -> Result<usize, Error> {
        downloads::purge_finished_before(&self.conn, cutoff_ms)
    }

    pub fn delete_download(&self, id: i64) -> Result<(), Error> {
        downloads::delete_download(&self.conn, id)
    }

    // Site permissions, zoom, blocker, search engines, favorites
    pub fn set_permission(
        &self,
        origin: &str,
        permission: PermissionKind,
        decision: PermissionDecision,
    ) -> Result<(), Error> {
        site_data::set_permission(&self.conn, origin, permission, decision)
    }

    /// Answers given to sites embedded in `top`.
    pub fn list_embedded_permissions(
        &self,
        top: &str,
    ) -> Result<Vec<(String, PermissionKind)>, Error> {
        site_data::list_embedded_permissions(&self.conn, top)
    }

    pub fn list_permissions(&self, origin: &str) -> Result<Vec<SitePermissionRow>, Error> {
        site_data::list_permissions(&self.conn, origin)
    }

    pub fn get_site_zoom(&self, origin: &str) -> Result<f64, Error> {
        site_data::get_site_zoom(&self.conn, origin)
    }

    pub fn set_site_zoom(&self, origin: &str, zoom: f64) -> Result<f64, Error> {
        site_data::set_site_zoom(&self.conn, origin, zoom)
    }

    /// The zoom saved for `origin`, or `None` when it follows the default zoom.
    pub fn get_saved_site_zoom(&self, origin: &str) -> Result<Option<f64>, Error> {
        site_data::get_saved_site_zoom(&self.conn, origin)
    }

    /// Save a zoom; one equal to `default` is removed instead, so the site follows the default.
    pub fn set_site_zoom_from(&self, origin: &str, zoom: f64, default: f64) -> Result<f64, Error> {
        site_data::set_site_zoom_from(&self.conn, origin, zoom, default)
    }

    pub fn is_blocker_exempt(&self, host: &str) -> Result<bool, Error> {
        site_data::is_blocker_exempt(&self.conn, host)
    }

    pub fn set_blocker_exempt(&self, host: &str, exempt: bool) -> Result<(), Error> {
        site_data::set_blocker_exempt(&self.conn, host, exempt)
    }

    /// Sites with a stored answer or zoom: (origin, answers that are not Ask, zoom).
    pub fn list_changed_sites(&self) -> Result<Vec<site_data::ChangedSite>, Error> {
        site_data::list_changed_sites(&self.conn)
    }

    /// Forget a site's answers (embedded ones included) and its zoom.
    pub fn reset_site(&self, origin: &str) -> Result<(), Error> {
        site_data::reset_site(&self.conn, origin)
    }

    pub fn list_blocker_exceptions(&self) -> Result<Vec<String>, Error> {
        site_data::list_blocker_exceptions(&self.conn)
    }

    pub fn list_search_engines(&self) -> Result<Vec<SearchEngine>, Error> {
        site_data::list_search_engines(&self.conn)
    }

    pub fn add_custom_search_engine(
        &self,
        name: &str,
        url_template: &str,
    ) -> Result<SearchEngine, Error> {
        site_data::add_custom_search_engine(&self.conn, name, url_template)
    }

    pub fn set_default_search_engine(&self, keyword: &str) -> Result<(), Error> {
        site_data::set_default_search_engine(&self.conn, keyword)
    }

    pub fn default_search_template(&self) -> String {
        site_data::default_search_template(&self.conn)
    }

    pub fn list_favorites(&self) -> Result<Vec<FavoriteTile>, Error> {
        site_data::list_favorites(&self.conn)
    }

    pub fn save_favorites(&self, tiles: &[FavoriteTile]) -> Result<(), Error> {
        site_data::save_favorites(&self.conn, tiles)
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    fn tab(i: i64, pinned: bool, active: bool) -> SessionTab {
        SessionTab {
            id: 100 + i,
            url: format!("https://example.com/{i}"),
            title: format!("t{i}"),
            pinned,
            position: i,
            active,
            interaction_state: (i % 2 == 0).then(|| vec![i as u8, 0, 255]),
        }
    }
    fn five() -> Vec<SessionTab> {
        (0..5).map(|i| tab(i, i < 2, i == 3)).collect()
    }
    fn mem() -> Store {
        Store::open(":memory:").unwrap()
    }

    #[test]
    fn changed_sites_list_answers_and_zoom_and_reset_forgets_them() {
        let s = mem();
        let a = "https://a.example";
        s.set_permission(a, PermissionKind::Camera, PermissionDecision::Allow)
            .unwrap();
        s.set_permission(
            "https://embed.example^https://a.example",
            PermissionKind::Location,
            PermissionDecision::Block,
        )
        .unwrap();
        s.set_site_zoom("https://b.example", 1.25).unwrap();
        let sites = s.list_changed_sites().unwrap();
        assert_eq!(sites.len(), 2);
        assert_eq!(sites[0].0, a);
        assert_eq!(sites[0].1.len(), 1);
        assert_eq!(sites[0].1[0].permission, PermissionKind::Camera);
        assert!(sites[0].2.is_none());
        assert!((sites[1].2.unwrap() - 1.25).abs() < 0.001);
        assert_eq!(sites[1].0, "https://b.example");
        assert!(sites[1].1.is_empty());
        s.reset_site(a).unwrap();
        assert!(s.list_embedded_permissions(a).unwrap().is_empty());
        assert_eq!(s.list_changed_sites().unwrap().len(), 1);
    }

    #[test]
    fn roundtrip() {
        let mut s = mem();
        s.save_session(&five()).unwrap();
        assert_eq!(s.load_session().unwrap(), five());
        s.integrity_check().unwrap();
    }

    #[test]
    fn save_twice_no_dupes() {
        let mut s = mem();
        s.save_session(&five()).unwrap();
        s.save_session(&five()).unwrap();
        assert_eq!(s.load_session().unwrap().len(), 5);
    }

    #[test]
    fn empty() {
        let mut s = mem();
        assert!(s.load_session().unwrap().is_empty());
        s.save_session(&five()).unwrap();
        s.save_session(&[]).unwrap();
        assert!(s.load_session().unwrap().is_empty());
    }

    #[test]
    fn failed_save_keeps_old() {
        let mut s = mem();
        s.save_session(&five()).unwrap();
        let mut bad = five();
        bad[4].id = bad[0].id;
        bad[4].url = "https://bad".into();
        assert!(s.save_session(&bad).is_err());
        assert_eq!(s.load_session().unwrap(), five());
    }

    #[test]
    fn reopen_file_is_idempotent() {
        let p = std::env::temp_dir().join(format!("lethe-store-{}.db", std::process::id()));
        {
            let mut s = Store::open(&p).unwrap();
            s.save_session(&five()).unwrap();
        }
        let s = Store::open(&p).unwrap();
        assert_eq!(s.load_session().unwrap(), five());
        for ext in ["", "-wal", "-shm"] {
            let _ = std::fs::remove_file(format!("{}{ext}", p.display()));
        }
    }

    #[test]
    fn history_bookmarks_downloads_and_site_data_roundtrip() {
        let s = mem();
        s.record_visit("https://rust-lang.org/", "Rust").unwrap();
        s.record_visit("https://rust-lang.org/", "Rust Lang")
            .unwrap();
        let hist = s.query_history("rust", 20).unwrap();
        assert_eq!(hist.len(), 1);
        assert_eq!(hist[0].visit_count, 2);
        assert_eq!(hist[0].title, "Rust Lang");

        let fid = s.create_bookmark_folder("Work").unwrap();
        let bkm = s
            .save_bookmark("https://rust-lang.org/", "Rust", Some(fid))
            .unwrap();
        assert_eq!(bkm.folder_name, "Work");
        assert!(
            s.find_bookmark_by_url("https://rust-lang.org/")
                .unwrap()
                .is_some()
        );
        s.remove_bookmark(bkm.id).unwrap();
        assert!(
            s.find_bookmark_by_url("https://rust-lang.org/")
                .unwrap()
                .is_none()
        );

        let dl = s
            .record_download_started("https://x.test/a.zip", "/tmp/a.zip", "a.zip")
            .unwrap();
        s.finish_download(dl, DownloadState::Completed, Some("/tmp/a.zip"), None)
            .unwrap();
        assert_eq!(
            s.list_downloads().unwrap()[0].state,
            DownloadState::Completed
        );

        s.set_permission(
            "https://x.test",
            PermissionKind::Camera,
            PermissionDecision::Allow,
        )
        .unwrap();
        let perms = s.list_permissions("https://x.test").unwrap();
        assert_eq!(
            perms
                .iter()
                .find(|p| p.permission == PermissionKind::Camera)
                .unwrap()
                .decision,
            PermissionDecision::Allow
        );

        s.set_site_zoom("https://x.test", 1.25).unwrap();
        assert!((s.get_site_zoom("https://x.test").unwrap() - 1.25).abs() < 0.001);
        // With a default of 125%, 100% is the site's own choice and 125% is the default.
        s.set_site_zoom_from("https://x.test", 1.0, 1.25).unwrap();
        assert_eq!(s.get_saved_site_zoom("https://x.test").unwrap(), Some(1.0));
        s.set_site_zoom_from("https://x.test", 1.25, 1.25).unwrap();
        assert_eq!(s.get_saved_site_zoom("https://x.test").unwrap(), None);

        s.set_blocker_exempt("x.test", true).unwrap();
        assert!(s.is_blocker_exempt("X.TEST").unwrap());
        assert_eq!(s.list_search_engines().unwrap().len(), 4);
        assert_eq!(
            s.default_search_template(),
            "https://www.google.com/search?q={searchTerms}"
        );
        let defaults: Vec<_> = s
            .list_search_engines()
            .unwrap()
            .into_iter()
            .filter(|e| e.is_default)
            .map(|e| e.keyword)
            .collect();
        assert_eq!(defaults, ["google"]);
    }

    #[test]
    fn copy_bookmarks_keeps_folders_and_leaves_the_source_alone() {
        let src = Store::open(":memory:").unwrap();
        let dst = Store::open(":memory:").unwrap();
        let work = src.create_bookmark_folder("Work").unwrap();
        src.save_bookmark("https://a.test/", "A", Some(work))
            .unwrap();
        src.save_bookmark("https://b.test/", "B", None).unwrap();
        assert_eq!(src.copy_bookmarks_to(&dst).unwrap(), 2);
        let copied = dst.list_bookmarks(None, "").unwrap();
        assert_eq!(copied.len(), 2);
        let a = copied.iter().find(|b| b.url == "https://a.test/").unwrap();
        assert_eq!(a.folder_name, "Work");
        assert_eq!(src.list_bookmarks(None, "").unwrap().len(), 2);
        // Nothing but bookmarks moves: history stays behind.
        src.record_visit("https://a.test/", "A").unwrap();
        assert_eq!(src.copy_bookmarks_to(&dst).unwrap(), 2);
        assert!(dst.query_history("", 10).unwrap().is_empty());
    }

    #[test]
    fn purge_removes_only_old_finished_downloads() {
        let s = Store::open(":memory:").unwrap();
        let old_done = s
            .record_download_started("https://a.test/a", "/tmp/a", "a")
            .unwrap();
        s.finish_download(old_done, DownloadState::Completed, Some("/tmp/a"), None)
            .unwrap();
        let old_active = s
            .record_download_started("https://a.test/b", "/tmp/b", "b")
            .unwrap();
        let failed = s
            .record_download_rejected("https://a.test/c", "c", "nope")
            .unwrap();
        // Everything above was written "now"; a cutoff in the past removes nothing.
        assert_eq!(s.purge_finished_downloads_before(0).unwrap(), 0);
        assert_eq!(s.list_downloads().unwrap().len(), 3);
        // A cutoff in the future removes finished rows only; the active one stays.
        let future = i64::MAX / 2;
        assert_eq!(s.purge_finished_downloads_before(future).unwrap(), 2);
        let left = s.list_downloads().unwrap();
        assert_eq!(left.len(), 1);
        assert_eq!(left[0].id, old_active);
        assert!(left.iter().all(|d| d.id != old_done && d.id != failed));
    }

    #[test]
    fn archived_tabs_search_restore_and_empty_state() {
        let s = Store::open(":memory:").unwrap();
        assert_eq!(s.count_archived_tabs().unwrap(), 0);
        assert!(s.list_archived_tabs("", 50).unwrap().is_empty());
        let a = s
            .archive_tab("https://a.test/docs", "Rust Book", 1_000)
            .unwrap();
        let b = s
            .archive_tab("https://b.test/", "Cooking 100%", 2_000)
            .unwrap();
        assert!(s.archive_tab("  ", "x", 3_000).is_err());

        let all = s.list_archived_tabs("", 50).unwrap();
        assert_eq!(all.iter().map(|t| t.id).collect::<Vec<_>>(), [b, a]);
        let hit = s.list_archived_tabs("rust", 50).unwrap();
        assert_eq!(hit.len(), 1);
        assert_eq!(hit[0].url, "https://a.test/docs");
        // Wildcards in the query are literal text, and a search deletes nothing.
        assert_eq!(s.list_archived_tabs("100%", 50).unwrap().len(), 1);
        assert!(s.list_archived_tabs("%", 50).unwrap().len() == 1);
        assert_eq!(s.count_archived_tabs().unwrap(), 2);

        let taken = s.take_archived_tab(a).unwrap().unwrap();
        assert_eq!(taken.title, "Rust Book");
        assert!(s.take_archived_tab(a).unwrap().is_none());
        assert_eq!(s.count_archived_tabs().unwrap(), 1);
    }

    #[test]
    fn session_icons_keep_their_positions_and_are_replaced() {
        let s = Store::open(":memory:").unwrap();
        s.save_session_icons(&[Some("data:image/png;base64,A".into()), None])
            .unwrap();
        s.save_session_icons(&[None, Some("data:image/png;base64,B".into())])
            .unwrap();
        assert_eq!(
            s.load_session_icons().unwrap(),
            [(1, "data:image/png;base64,B".to_owned())]
        );
    }

    #[test]
    fn session_activity_roundtrip_replaces_rows() {
        let s = Store::open(":memory:").unwrap();
        assert!(s.load_session_activity().unwrap().is_empty());
        s.save_session_activity(&[10, 20, 30]).unwrap();
        s.save_session_activity(&[40, 50]).unwrap();
        assert_eq!(s.load_session_activity().unwrap(), [(0, 40), (1, 50)]);
    }

    #[test]
    fn v1_db_migrates_cleanly_to_v2() {
        let p = std::env::temp_dir().join(format!("lethe-store-mig-{}.db", std::process::id()));
        let _ = std::fs::remove_file(&p);
        {
            let conn = Connection::open(&p).unwrap();
            conn.execute_batch(&format!(
                "BEGIN; {MIGRATION_1} PRAGMA user_version=1; COMMIT;"
            ))
            .unwrap();
        }
        let s = Store::open(&p).unwrap();
        s.integrity_check().unwrap();
        assert!(!s.list_bookmark_folders().unwrap().is_empty());
        for ext in ["", "-wal", "-shm"] {
            let _ = std::fs::remove_file(format!("{}{ext}", p.display()));
        }
    }

    #[test]
    fn bookmark_folders_nest_move_and_delete() -> Result<(), Error> {
        let s = Store::open(":memory:")?;
        let path = |p: &[&str]| p.iter().map(|n| (*n).to_owned()).collect::<Vec<_>>();
        let deep = s
            .bookmark_folder_for_path(&path(&["Work", "Api", "Docs", "Old"]))?
            .ok_or(Error::InvalidInput("no folder".into()))?;
        // Same names under another parent are different folders.
        let other = s
            .bookmark_folder_for_path(&path(&["Home", "Docs"]))?
            .ok_or(Error::InvalidInput("no folder".into()))?;
        assert_eq!(
            s.bookmark_folder_path(deep)?,
            path(&["Work", "Api", "Docs", "Old"])
        );
        assert_eq!(
            s.bookmark_folder_for_path(&path(&["work", "api", "docs", "old"]))?,
            Some(deep)
        );
        s.save_bookmark("https://deep.test/", "Deep", Some(deep))?;
        let work = s.create_bookmark_folder("Work")?;
        assert_eq!(s.list_bookmarks(Some(work), "")?.len(), 1);
        // Not into its own subfolder.
        assert!(s.move_bookmark_folder(work, Some(deep), None).is_err());
        s.move_bookmark_folder(work, Some(other), None)?;
        assert_eq!(
            s.bookmark_folder_path(deep)?[..2],
            path(&["Home", "Docs"])[..]
        );
        s.delete_bookmark_folder(work)?;
        assert!(s.list_bookmarks(None, "")?.is_empty());
        assert!(s.list_bookmark_folders()?.iter().all(|f| f.name != "Api"));
        s.set_ui_state("k", "1")?;
        s.set_ui_state("k", "2")?;
        assert_eq!(s.ui_state("k").as_deref(), Some("2"));
        Ok(())
    }

    #[test]
    fn moving_a_bookmark_orders_it_and_empty_folders_are_pruned() -> Result<(), Error> {
        let s = Store::open(":memory:")?;
        let from = s.create_bookmark_folder("Flat")?;
        let to = s.create_bookmark_folder("Tree")?;
        let a = s.save_bookmark("https://a.test/", "A", Some(to))?;
        let b = s.save_bookmark("https://b.test/", "B", Some(from))?;
        s.move_bookmark(b.id, to, Some(a.id))?;
        let titles: Vec<String> = s
            .list_bookmarks(Some(to), "")?
            .into_iter()
            .map(|b| b.title)
            .collect();
        assert_eq!(titles, ["B", "A"]);
        s.prune_empty_bookmark_folders(&[from, to])?;
        let names: Vec<String> = s
            .list_bookmark_folders()?
            .into_iter()
            .map(|f| f.name)
            .collect();
        assert!(!names.contains(&"Flat".to_owned()));
        assert!(names.contains(&"Tree".to_owned()));
        Ok(())
    }

    #[test]
    fn removing_empty_folders_keeps_bookmarks_and_the_default() -> Result<(), Error> {
        let s = Store::open(":memory:")?;
        let path = |p: &[&str]| p.iter().map(|n| (*n).to_owned()).collect::<Vec<_>>();
        s.bookmark_folder_for_path(&path(&["Empty", "Inside", "Deeper"]))?;
        let used = s.bookmark_folder_for_path(&path(&["Used", "Leaf"]))?;
        s.save_bookmark("https://a.test/", "A", used)?;
        assert_eq!(s.remove_empty_bookmark_folders()?, 3);
        assert_eq!(s.remove_empty_bookmark_folders()?, 0);
        let names: Vec<String> = s
            .list_bookmark_folders()?
            .into_iter()
            .map(|f| f.name)
            .collect();
        assert_eq!(names.len(), 3, "{names:?}");
        assert_eq!(s.list_bookmarks(None, "")?.len(), 1);
        Ok(())
    }
}
