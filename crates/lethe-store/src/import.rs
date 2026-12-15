//! Reads another browser's history for import (FR-BKM-03). The other browser's files are only
//! copied, never opened in place, and the copy is removed again. Only recent web addresses are
//! taken: at most [`MAX_VISITS`] from the last [`MAX_AGE_DAYS`] days, newest first.

use crate::Error;
use rusqlite::{Connection, params};
use std::{collections::HashSet, fs, path::Path};

pub const MAX_VISITS: usize = 10_000;
pub const MAX_AGE_DAYS: i64 = 90;

/// Microseconds between 1601-01-01 (Chromium's clock) and the Unix epoch.
const CHROMIUM_EPOCH_US: i64 = 11_644_473_600_000_000;
/// Seconds between the Unix epoch and 2001-01-01 (Safari's clock).
const APPLE_EPOCH_S: i64 = 978_307_200;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HistoryFormat {
    /// Chrome, Arc and other Chromium browsers (`History`).
    Chromium,
    /// Safari and Safari Technology Preview (`History.db`).
    Safari,
    /// Firefox, Zen and other Gecko browsers (`places.sqlite`).
    Firefox,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImportedVisit {
    pub url: String,
    pub title: String,
    pub visited_at_ms: i64,
    pub visit_count: i64,
}

/// Copy `file` (and its write-ahead log) into `scratch`, read it, and remove `scratch` again.
pub fn read_history(
    format: HistoryFormat,
    file: &Path,
    scratch: &Path,
    now_ms: i64,
) -> Result<Vec<ImportedVisit>, Error> {
    let _ = fs::remove_dir_all(scratch);
    let result = copy_and_read(format, file, scratch, now_ms);
    let _ = fs::remove_dir_all(scratch);
    result
}

/// A copy of `file` with its logs, opened from `scratch`.
fn open_copy(file: &Path, scratch: &Path) -> Result<Connection, Error> {
    fs::create_dir_all(scratch)?;
    let copy = scratch.join("history.db");
    fs::copy(file, &copy)?;
    // Recent visits may still sit in the log next to the database.
    for suffix in ["-wal", "-journal"] {
        let mut log = file.as_os_str().to_owned();
        log.push(suffix);
        let _ = fs::copy(&log, scratch.join(format!("history.db{suffix}")));
    }
    Ok(Connection::open(&copy)?)
}

fn copy_and_read(
    format: HistoryFormat,
    file: &Path,
    scratch: &Path,
    now_ms: i64,
) -> Result<Vec<ImportedVisit>, Error> {
    let conn = open_copy(file, scratch)?;
    let oldest_ms = now_ms.saturating_sub(MAX_AGE_DAYS * 86_400_000);
    let (sql, since) = match format {
        HistoryFormat::Chromium => (
            "SELECT url, title, last_visit_time, visit_count FROM urls
             WHERE hidden = 0 AND last_visit_time >= ?1 ORDER BY last_visit_time DESC",
            oldest_ms
                .saturating_mul(1000)
                .saturating_add(CHROMIUM_EPOCH_US),
        ),
        HistoryFormat::Safari => (
            "SELECT i.url, v.title, CAST(v.visit_time AS INTEGER), i.visit_count
             FROM history_visits v JOIN history_items i ON i.id = v.history_item
             WHERE v.visit_time >= ?1 ORDER BY v.visit_time DESC",
            oldest_ms / 1000 - APPLE_EPOCH_S,
        ),
        // Gecko keeps microseconds since the Unix epoch.
        HistoryFormat::Firefox => (
            "SELECT url, title, last_visit_date, visit_count FROM moz_places
             WHERE hidden = 0 AND last_visit_date >= ?1 ORDER BY last_visit_date DESC",
            oldest_ms.saturating_mul(1000),
        ),
    };
    let mut statement = conn.prepare(sql)?;
    let mut rows = statement.query(params![since])?;
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    while let Some(row) = rows.next()? {
        let url: String = row.get(0)?;
        if !(url.starts_with("http://") || url.starts_with("https://")) || url.len() > 2048 {
            continue;
        }
        // Safari has one row per visit: the first one of an address is its latest.
        if !seen.insert(url.clone()) {
            continue;
        }
        let title: Option<String> = row.get(1)?;
        let at: i64 = row.get(2)?;
        let visit_count: i64 = row.get(3)?;
        out.push(ImportedVisit {
            title: title
                .filter(|t| !t.trim().is_empty())
                .unwrap_or_else(|| url.clone()),
            visited_at_ms: match format {
                HistoryFormat::Chromium => (at - CHROMIUM_EPOCH_US) / 1000,
                HistoryFormat::Safari => (at + APPLE_EPOCH_S) * 1000,
                HistoryFormat::Firefox => at / 1000,
            },
            visit_count: visit_count.max(1),
            url,
        });
        if out.len() >= MAX_VISITS {
            break;
        }
    }
    Ok(out)
}

/// Folder names from the top level down, title, address.
pub type ImportedBookmark = (Vec<String>, String, String);

/// Bookmarks of a Gecko browser's `places.sqlite` (U-26). The toolbar is the top level, as the
/// bookmarks bar of other browsers; the menu, other and mobile bookmarks become folders.
pub fn read_firefox_bookmarks(file: &Path, scratch: &Path) -> Result<Vec<ImportedBookmark>, Error> {
    let _ = fs::remove_dir_all(scratch);
    let result = open_copy(file, scratch).and_then(|conn| firefox_bookmarks(&conn));
    let _ = fs::remove_dir_all(scratch);
    result
}

fn firefox_bookmarks(conn: &Connection) -> Result<Vec<ImportedBookmark>, Error> {
    struct Node {
        id: i64,
        parent: i64,
        kind: i64,
        title: String,
        guid: String,
        url: Option<String>,
    }
    let mut statement = conn.prepare(
        "SELECT b.id, b.parent, b.type, COALESCE(b.title, ''), COALESCE(b.guid, ''), p.url
         FROM moz_bookmarks b LEFT JOIN moz_places p ON p.id = b.fk
         ORDER BY b.parent, b.position",
    )?;
    let nodes = statement
        .query_map([], |r| {
            Ok(Node {
                id: r.get(0)?,
                parent: r.get(1)?,
                kind: r.get(2)?,
                title: r.get(3)?,
                guid: r.get(4)?,
                url: r.get(5)?,
            })
        })?
        .collect::<Result<Vec<_>, _>>()?;
    let mut children: std::collections::HashMap<i64, Vec<&Node>> = std::collections::HashMap::new();
    for node in &nodes {
        children.entry(node.parent).or_default().push(node);
    }
    fn walk(
        id: i64,
        children: &std::collections::HashMap<i64, Vec<&Node>>,
        folders: &mut Vec<String>,
        out: &mut Vec<ImportedBookmark>,
    ) {
        for node in children.get(&id).into_iter().flatten() {
            match node.kind {
                1 => {
                    if let Some(url) = &node.url
                        && (url.starts_with("http://") || url.starts_with("https://"))
                        && url.len() <= 2048
                    {
                        let title = if node.title.trim().is_empty() {
                            url.clone()
                        } else {
                            node.title.clone()
                        };
                        out.push((folders.clone(), title, url.clone()));
                    }
                }
                2 => {
                    let named = !node.title.trim().is_empty();
                    if named {
                        folders.push(node.title.clone());
                    }
                    walk(node.id, children, folders, out);
                    if named {
                        folders.pop();
                    }
                }
                _ => {}
            }
        }
    }
    let mut out = Vec::new();
    for (guid, folder) in [
        ("toolbar_____", None),
        ("menu________", Some("Bookmarks Menu")),
        ("unfiled_____", Some("Other Bookmarks")),
        ("mobile______", Some("Mobile Bookmarks")),
    ] {
        let Some(root) = nodes.iter().find(|n| n.guid == guid) else {
            continue;
        };
        let mut folders: Vec<String> = folder.map(str::to_owned).into_iter().collect();
        walk(root.id, &children, &mut folders, &mut out);
    }
    let mut seen = HashSet::new();
    out.retain(|(_, _, url)| seen.insert(url.clone()));
    Ok(out)
}

/// Add the addresses Lethe does not know yet; its own entries are left as they are.
pub(crate) fn add(conn: &mut Connection, visits: &[ImportedVisit]) -> Result<usize, Error> {
    let tx = conn.transaction()?;
    let mut added = 0;
    {
        let mut insert = tx.prepare(
            "INSERT INTO history (url, title, visited_at, visit_count)
             SELECT ?1, ?2, ?3, ?4 WHERE NOT EXISTS (SELECT 1 FROM history WHERE url = ?1)",
        )?;
        for visit in visits {
            added += insert.execute(params![
                visit.url,
                visit.title,
                visit.visited_at_ms,
                visit.visit_count
            ])?;
        }
    }
    tx.commit()?;
    Ok(added)
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::*;
    use std::path::PathBuf;

    const NOW_MS: i64 = 1_796_800_000_000;
    const DAY_MS: i64 = 86_400_000;

    fn folder(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("lethe-import-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn chromium_time(ms: i64) -> i64 {
        ms * 1000 + CHROMIUM_EPOCH_US
    }

    #[test]
    fn reads_recent_web_addresses_from_a_chromium_file() {
        let dir = folder("chromium");
        let file = dir.join("History");
        let conn = Connection::open(&file).unwrap();
        conn.execute_batch(
            "CREATE TABLE urls (url TEXT, title TEXT, visit_count INTEGER,
             last_visit_time INTEGER, hidden INTEGER)",
        )
        .unwrap();
        for (url, title, age_days, hidden) in [
            ("https://new.example/", "New", 1, 0),
            ("https://old.example/", "Old", MAX_AGE_DAYS + 1, 0),
            ("chrome://settings/", "Settings", 1, 0),
            ("https://frame.example/", "Hidden", 1, 1),
            ("http://untitled.example/", "", 2, 0),
        ] {
            conn.execute(
                "INSERT INTO urls VALUES (?1, ?2, 3, ?3, ?4)",
                params![
                    url,
                    title,
                    chromium_time(NOW_MS - age_days * DAY_MS),
                    hidden
                ],
            )
            .unwrap();
        }
        drop(conn);
        let scratch = dir.join("scratch");
        let visits = read_history(HistoryFormat::Chromium, &file, &scratch, NOW_MS).unwrap();
        let urls: Vec<_> = visits.iter().map(|v| v.url.as_str()).collect();
        assert_eq!(urls, ["https://new.example/", "http://untitled.example/"]);
        assert_eq!(visits[0].visited_at_ms, NOW_MS - DAY_MS);
        assert_eq!(visits[1].title, "http://untitled.example/");
        assert!(!scratch.exists(), "the copy must not be left behind");
        let _ = fs::remove_dir_all(dir);
    }

    fn firefox_places(dir: &Path) -> PathBuf {
        let file = dir.join("places.sqlite");
        let conn = Connection::open(&file).unwrap();
        conn.execute_batch(
            "CREATE TABLE moz_places (id INTEGER PRIMARY KEY, url TEXT, title TEXT,
               visit_count INTEGER, hidden INTEGER, last_visit_date INTEGER);
             CREATE TABLE moz_bookmarks (id INTEGER PRIMARY KEY, type INTEGER, fk INTEGER,
               parent INTEGER, position INTEGER, title TEXT, guid TEXT);
             INSERT INTO moz_bookmarks VALUES (1, 2, NULL, 0, 0, '', 'root________');
             INSERT INTO moz_bookmarks VALUES (2, 2, NULL, 1, 0, 'menu', 'menu________');
             INSERT INTO moz_bookmarks VALUES (3, 2, NULL, 1, 1, 'toolbar', 'toolbar_____');
             INSERT INTO moz_bookmarks VALUES (4, 2, NULL, 1, 2, 'tags', 'tags________');
             INSERT INTO moz_bookmarks VALUES (5, 2, NULL, 1, 3, 'unfiled', 'unfiled_____');
             INSERT INTO moz_bookmarks VALUES (6, 2, NULL, 3, 0, 'Dev', 'aaaaaaaaaaaa');
             INSERT INTO moz_bookmarks VALUES (7, 1, 1, 6, 0, 'Rust', 'bbbbbbbbbbbb');
             INSERT INTO moz_bookmarks VALUES (8, 1, 2, 2, 0, NULL, 'cccccccccccc');
             INSERT INTO moz_bookmarks VALUES (9, 1, 3, 5, 0, 'Place', 'dddddddddddd');
             INSERT INTO moz_bookmarks VALUES (10, 1, 4, 3, 1, 'About', 'eeeeeeeeeeee');",
        )
        .unwrap();
        for (id, url, title, age_days, hidden) in [
            (1, "https://www.rust-lang.org/", "Rust", 1, 0),
            (2, "https://menu.example/", "Menu", MAX_AGE_DAYS + 5, 0),
            (3, "place:sort=8", "Recent", 1, 0),
            (4, "about:config", "Config", 1, 0),
            (5, "https://hidden.example/", "Hidden", 1, 1),
        ] {
            conn.execute(
                "INSERT INTO moz_places VALUES (?1, ?2, ?3, 2, ?4, ?5)",
                params![id, url, title, hidden, (NOW_MS - age_days * DAY_MS) * 1000],
            )
            .unwrap();
        }
        file
    }

    #[test]
    fn reads_firefox_bookmarks_with_their_folders_and_recent_history() {
        let dir = folder("firefox");
        let file = firefox_places(&dir);
        let scratch = dir.join("scratch");
        let marks = read_firefox_bookmarks(&file, &scratch).unwrap();
        assert_eq!(
            marks,
            [
                (
                    vec!["Dev".to_owned()],
                    "Rust".to_owned(),
                    "https://www.rust-lang.org/".to_owned()
                ),
                (
                    vec!["Bookmarks Menu".to_owned()],
                    "https://menu.example/".to_owned(),
                    "https://menu.example/".to_owned()
                ),
            ]
        );
        assert!(!scratch.exists());
        let visits = read_history(HistoryFormat::Firefox, &file, &scratch, NOW_MS).unwrap();
        let urls: Vec<_> = visits.iter().map(|v| v.url.as_str()).collect();
        assert_eq!(urls, ["https://www.rust-lang.org/"]);
        assert_eq!(visits[0].visited_at_ms, NOW_MS - DAY_MS);
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn reads_the_latest_safari_visit_of_each_address() {
        let dir = folder("safari");
        let file = dir.join("History.db");
        let conn = Connection::open(&file).unwrap();
        conn.execute_batch(
            "CREATE TABLE history_items (id INTEGER PRIMARY KEY, url TEXT, visit_count INTEGER);
             CREATE TABLE history_visits (history_item INTEGER, visit_time REAL, title TEXT);
             INSERT INTO history_items VALUES (1, 'https://a.example/', 2)",
        )
        .unwrap();
        for (age_days, title) in [(5, "Earlier"), (1, "Latest")] {
            let seconds = (NOW_MS - age_days * DAY_MS) / 1000 - APPLE_EPOCH_S;
            conn.execute(
                "INSERT INTO history_visits VALUES (1, ?1, ?2)",
                params![seconds, title],
            )
            .unwrap();
        }
        drop(conn);
        let visits =
            read_history(HistoryFormat::Safari, &file, &dir.join("scratch"), NOW_MS).unwrap();
        assert_eq!(visits.len(), 1);
        assert_eq!(visits[0].title, "Latest");
        assert_eq!(visits[0].visited_at_ms, NOW_MS - DAY_MS);
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn a_broken_or_missing_file_is_an_error() {
        let dir = folder("broken");
        let file = dir.join("History");
        fs::write(&file, b"not a database").unwrap();
        let scratch = dir.join("scratch");
        assert!(read_history(HistoryFormat::Chromium, &file, &scratch, NOW_MS).is_err());
        assert!(read_history(HistoryFormat::Safari, &dir.join("none"), &scratch, NOW_MS).is_err());
        assert!(!scratch.exists());
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn importing_twice_adds_nothing_the_second_time() {
        let dir = folder("add");
        let mut store = crate::Store::open(dir.join("lethe.db")).unwrap();
        store.record_visit("https://mine.example/", "Mine").unwrap();
        let visit = |url: &str| ImportedVisit {
            url: url.into(),
            title: "Imported".into(),
            visited_at_ms: NOW_MS,
            visit_count: 4,
        };
        let visits = [
            visit("https://mine.example/"),
            visit("https://theirs.example/"),
        ];
        assert_eq!(store.import_history(&visits).unwrap(), 1);
        assert_eq!(store.import_history(&visits).unwrap(), 0);
        let entries = store.query_history("example", 10).unwrap();
        assert_eq!(entries.len(), 2);
        assert!(entries.iter().any(|e| e.title == "Mine"));
        let _ = fs::remove_dir_all(dir);
    }
}
