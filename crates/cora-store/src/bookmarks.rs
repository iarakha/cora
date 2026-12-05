//! Bookmarks & folders CRUD (FR-BKM-01..03).

use crate::{Error, history::now_epoch_ms};
use rusqlite::{Connection, params};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BookmarkFolder {
    pub id: i64,
    pub name: String,
    pub count: i64,
    pub position: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Bookmark {
    pub id: i64,
    pub folder_id: Option<i64>,
    pub folder_name: String,
    pub title: String,
    pub url: String,
    pub position: i64,
    pub created_at: i64,
    pub updated_at: i64,
}

pub fn ensure_default_folder(conn: &Connection) -> Result<i64, Error> {
    let existing: Option<i64> = conn
        .query_row(
            "SELECT id FROM bookmark_folders ORDER BY position ASC, id ASC LIMIT 1",
            [],
            |r| r.get(0),
        )
        .ok();
    if let Some(id) = existing {
        return Ok(id);
    }
    let now = now_epoch_ms();
    conn.execute(
        "INSERT INTO bookmark_folders (name, parent_id, position, created_at) VALUES ('Bookmarks', NULL, 0, ?1)",
        params![now],
    )?;
    Ok(conn.last_insert_rowid())
}

pub fn list_folders(conn: &Connection) -> Result<Vec<BookmarkFolder>, Error> {
    ensure_default_folder(conn)?;
    let mut st = conn.prepare(
        "SELECT f.id, f.name, f.position, COUNT(b.id) as cnt
         FROM bookmark_folders f
         LEFT JOIN bookmarks b ON b.folder_id = f.id
         GROUP BY f.id
         ORDER BY f.position ASC, f.id ASC",
    )?;
    let iter = st.query_map([], |r| {
        Ok(BookmarkFolder {
            id: r.get(0)?,
            name: r.get(1)?,
            position: r.get(2)?,
            count: r.get(3)?,
        })
    })?;
    Ok(iter.collect::<Result<Vec<_>, _>>()?)
}

pub fn create_folder(conn: &Connection, name: &str) -> Result<i64, Error> {
    let clean = name.trim();
    if clean.is_empty() || clean.len() > 200 {
        return Err(Error::InvalidInput("invalid folder name".into()));
    }
    let existing: Option<i64> = conn
        .query_row(
            "SELECT id FROM bookmark_folders WHERE lower(name) = lower(?1) LIMIT 1",
            params![clean],
            |r| r.get(0),
        )
        .ok();
    if let Some(id) = existing {
        return Ok(id);
    }
    let pos: i64 = conn.query_row(
        "SELECT COALESCE(MAX(position), -1) + 1 FROM bookmark_folders",
        [],
        |r| r.get(0),
    )?;
    conn.execute(
        "INSERT INTO bookmark_folders (name, parent_id, position, created_at) VALUES (?1, NULL, ?2, ?3)",
        params![clean, pos, now_epoch_ms()],
    )?;
    Ok(conn.last_insert_rowid())
}

pub fn find_by_url(conn: &Connection, url: &str) -> Result<Option<Bookmark>, Error> {
    let mut st = conn.prepare(
        "SELECT b.id, b.folder_id, COALESCE(f.name, 'Bookmarks'), b.title, b.url, b.position, b.created_at, b.updated_at
         FROM bookmarks b
         LEFT JOIN bookmark_folders f ON f.id = b.folder_id
         WHERE b.url = ?1 LIMIT 1",
    )?;
    let mut rows = st.query_map(params![url.trim()], row_to_bookmark)?;
    match rows.next() {
        Some(row) => Ok(Some(row?)),
        None => Ok(None),
    }
}

pub fn save_bookmark(
    conn: &Connection,
    url: &str,
    title: &str,
    folder_id: Option<i64>,
) -> Result<Bookmark, Error> {
    let clean_url = url.trim();
    if clean_url.is_empty() || clean_url.len() > 2048 {
        return Err(Error::InvalidInput("invalid bookmark URL".into()));
    }
    let clean_title = if title.trim().is_empty() {
        clean_url
    } else {
        title.trim()
    };
    let target_folder = match folder_id {
        Some(fid) => fid,
        None => ensure_default_folder(conn)?,
    };
    let now = now_epoch_ms();
    if let Some(existing) = find_by_url(conn, clean_url)? {
        conn.execute(
            "UPDATE bookmarks SET folder_id = ?1, title = ?2, updated_at = ?3 WHERE id = ?4",
            params![target_folder, clean_title, now, existing.id],
        )?;
        return find_by_url(conn, clean_url)?
            .ok_or_else(|| Error::InvalidInput("bookmark missing after update".into()));
    }
    let pos: i64 = conn.query_row(
        "SELECT COALESCE(MAX(position), -1) + 1 FROM bookmarks WHERE folder_id = ?1",
        params![target_folder],
        |r| r.get(0),
    )?;
    conn.execute(
        "INSERT INTO bookmarks (folder_id, title, url, position, created_at, updated_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?5)",
        params![target_folder, clean_title, clean_url, pos, now],
    )?;
    find_by_url(conn, clean_url)?
        .ok_or_else(|| Error::InvalidInput("bookmark missing after insert".into()))
}

pub fn update_bookmark(
    conn: &Connection,
    id: i64,
    title: &str,
    url: &str,
    folder_id: Option<i64>,
) -> Result<(), Error> {
    let clean_url = url.trim();
    if clean_url.is_empty() || clean_url.len() > 2048 {
        return Err(Error::InvalidInput("invalid bookmark URL".into()));
    }
    let clean_title = if title.trim().is_empty() {
        clean_url
    } else {
        title.trim()
    };
    let fid = match folder_id {
        Some(f) => f,
        None => ensure_default_folder(conn)?,
    };
    conn.execute(
        "UPDATE bookmarks SET title = ?1, url = ?2, folder_id = ?3, updated_at = ?4 WHERE id = ?5",
        params![clean_title, clean_url, fid, now_epoch_ms(), id],
    )?;
    Ok(())
}

pub fn remove_bookmark(conn: &Connection, id: i64) -> Result<(), Error> {
    conn.execute("DELETE FROM bookmarks WHERE id = ?1", params![id])?;
    Ok(())
}

pub fn remove_by_url(conn: &Connection, url: &str) -> Result<(), Error> {
    conn.execute("DELETE FROM bookmarks WHERE url = ?1", params![url.trim()])?;
    Ok(())
}

pub fn list_bookmarks(
    conn: &Connection,
    folder_id: Option<i64>,
    query: &str,
) -> Result<Vec<Bookmark>, Error> {
    let needle = query.trim();
    let mut out = Vec::new();
    let pattern = format!("%{needle}%");
    let sql = match (folder_id, needle.is_empty()) {
        (Some(_), true) => {
            "SELECT b.id, b.folder_id, COALESCE(f.name, 'Bookmarks'), b.title, b.url, b.position, b.created_at, b.updated_at
             FROM bookmarks b LEFT JOIN bookmark_folders f ON f.id = b.folder_id
             WHERE b.folder_id = ?1 ORDER BY b.position ASC, b.id DESC"
        }
        (Some(_), false) => {
            "SELECT b.id, b.folder_id, COALESCE(f.name, 'Bookmarks'), b.title, b.url, b.position, b.created_at, b.updated_at
             FROM bookmarks b LEFT JOIN bookmark_folders f ON f.id = b.folder_id
             WHERE b.folder_id = ?1 AND (lower(b.title) LIKE lower(?2) OR lower(b.url) LIKE lower(?2))
             ORDER BY b.position ASC, b.id DESC"
        }
        (None, true) => {
            "SELECT b.id, b.folder_id, COALESCE(f.name, 'Bookmarks'), b.title, b.url, b.position, b.created_at, b.updated_at
             FROM bookmarks b LEFT JOIN bookmark_folders f ON f.id = b.folder_id
             ORDER BY b.updated_at DESC, b.id DESC"
        }
        (None, false) => {
            "SELECT b.id, b.folder_id, COALESCE(f.name, 'Bookmarks'), b.title, b.url, b.position, b.created_at, b.updated_at
             FROM bookmarks b LEFT JOIN bookmark_folders f ON f.id = b.folder_id
             WHERE lower(b.title) LIKE lower(?1) OR lower(b.url) LIKE lower(?1)
             ORDER BY b.updated_at DESC, b.id DESC"
        }
    };
    let mut st = conn.prepare(sql)?;
    match (folder_id, needle.is_empty()) {
        (Some(fid), true) => {
            for r in st.query_map(params![fid], row_to_bookmark)? {
                out.push(r?);
            }
        }
        (Some(fid), false) => {
            for r in st.query_map(params![fid, pattern], row_to_bookmark)? {
                out.push(r?);
            }
        }
        (None, true) => {
            for r in st.query_map([], row_to_bookmark)? {
                out.push(r?);
            }
        }
        (None, false) => {
            for r in st.query_map(params![pattern], row_to_bookmark)? {
                out.push(r?);
            }
        }
    }
    Ok(out)
}

fn row_to_bookmark(r: &rusqlite::Row<'_>) -> rusqlite::Result<Bookmark> {
    Ok(Bookmark {
        id: r.get(0)?,
        folder_id: r.get(1)?,
        folder_name: r.get(2)?,
        title: r.get(3)?,
        url: r.get(4)?,
        position: r.get(5)?,
        created_at: r.get(6)?,
        updated_at: r.get(7)?,
    })
}
