//! Bookmarks & folders CRUD (FR-BKM-01..03).

use crate::{Error, history::now_epoch_ms};
use rusqlite::{Connection, params};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BookmarkFolder {
    pub id: i64,
    pub name: String,
    /// Bookmarks directly in this folder, not counting its subfolders.
    pub count: i64,
    pub position: i64,
    pub parent_id: Option<i64>,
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
            "SELECT id FROM bookmark_folders WHERE parent_id IS NULL AND name = 'Bookmarks' ORDER BY id ASC LIMIT 1",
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
        "SELECT f.id, f.name, f.position, COUNT(b.id) as cnt, f.parent_id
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
            parent_id: r.get(4)?,
        })
    })?;
    Ok(iter.collect::<Result<Vec<_>, _>>()?)
}

/// The name as it is stored: trimmed and short enough for the table.
fn folder_name(name: &str) -> Result<String, Error> {
    let mut clean = name.trim().to_owned();
    while clean.len() > 200 {
        clean.pop();
    }
    if clean.is_empty() {
        return Err(Error::InvalidInput("invalid folder name".into()));
    }
    Ok(clean)
}

pub fn create_folder(conn: &Connection, name: &str) -> Result<i64, Error> {
    create_folder_in(conn, None, name)
}

/// The folder of that name inside `parent`, created when it is not there yet.
pub fn create_folder_in(conn: &Connection, parent: Option<i64>, name: &str) -> Result<i64, Error> {
    let clean = folder_name(name)?;
    let existing: Option<i64> = conn
        .query_row(
            "SELECT id FROM bookmark_folders WHERE lower(name) = lower(?1) AND parent_id IS ?2 LIMIT 1",
            params![clean, parent],
            |r| r.get(0),
        )
        .ok();
    if let Some(id) = existing {
        return Ok(id);
    }
    let pos: i64 = conn.query_row(
        "SELECT COALESCE(MAX(position), -1) + 1 FROM bookmark_folders WHERE parent_id IS ?1",
        params![parent],
        |r| r.get(0),
    )?;
    conn.execute(
        "INSERT INTO bookmark_folders (name, parent_id, position, created_at) VALUES (?1, ?2, ?3, ?4)",
        params![clean, parent, pos, now_epoch_ms()],
    )?;
    Ok(conn.last_insert_rowid())
}

/// The folder at `path`, creating what is missing. `None` for an empty path.
pub fn folder_for_path(conn: &Connection, path: &[String]) -> Result<Option<i64>, Error> {
    let mut parent = None;
    for name in path.iter().filter(|n| !n.trim().is_empty()) {
        parent = Some(create_folder_in(conn, parent, name)?);
    }
    Ok(parent)
}

pub fn rename_folder(conn: &Connection, id: i64, name: &str) -> Result<(), Error> {
    conn.execute(
        "UPDATE bookmark_folders SET name = ?1 WHERE id = ?2",
        params![folder_name(name)?, id],
    )?;
    Ok(())
}

pub fn rename_bookmark(conn: &Connection, id: i64, title: &str) -> Result<(), Error> {
    let clean = title.trim();
    if clean.is_empty() {
        return Err(Error::InvalidInput("a bookmark needs a name".into()));
    }
    conn.execute(
        "UPDATE bookmarks SET title = ?1, updated_at = ?2 WHERE id = ?3",
        params![clean, now_epoch_ms(), id],
    )?;
    Ok(())
}

/// The folder and every folder inside it.
const SUBTREE: &str = "WITH RECURSIVE sub(id) AS (SELECT ?1 UNION SELECT f.id FROM bookmark_folders f JOIN sub ON f.parent_id = sub.id)";

fn subtree(conn: &Connection, id: i64) -> Result<Vec<i64>, Error> {
    let mut st = conn.prepare(&format!("{SUBTREE} SELECT id FROM sub"))?;
    let ids = st.query_map(params![id], |r| r.get(0))?;
    Ok(ids.collect::<Result<Vec<_>, _>>()?)
}

/// Remove a folder with everything inside it.
pub fn delete_folder(conn: &Connection, id: i64) -> Result<(), Error> {
    let tx = conn.unchecked_transaction()?;
    tx.execute(
        &format!("{SUBTREE} DELETE FROM bookmarks WHERE folder_id IN (SELECT id FROM sub)"),
        params![id],
    )?;
    tx.execute(
        &format!("{SUBTREE} DELETE FROM bookmark_folders WHERE id IN (SELECT id FROM sub)"),
        params![id],
    )?;
    tx.commit()?;
    Ok(())
}

/// Delete every folder with no bookmark at any depth, except the default one. Returns how many.
pub fn remove_empty_folders(conn: &Connection) -> Result<usize, Error> {
    let keep = ensure_default_folder(conn)?;
    let mut removed = 0;
    loop {
        // Leaves first; a parent left with nothing is taken by the next round.
        let round = conn.execute(
            "DELETE FROM bookmark_folders WHERE id != ?1
             AND id NOT IN (SELECT folder_id FROM bookmarks WHERE folder_id IS NOT NULL)
             AND id NOT IN (SELECT parent_id FROM bookmark_folders WHERE parent_id IS NOT NULL)",
            params![keep],
        )?;
        if round == 0 {
            return Ok(removed);
        }
        removed += round;
    }
}

/// Put `id` before `before` (or last) and number the siblings in that order.
fn renumber(
    conn: &Connection,
    list: &str,
    update: &str,
    parent: Option<i64>,
    id: i64,
    before: Option<i64>,
) -> Result<(), Error> {
    let mut ids: Vec<i64> = conn
        .prepare(list)?
        .query_map(params![parent], |r| r.get(0))?
        .collect::<Result<_, _>>()?;
    ids.retain(|other| *other != id);
    let at = before
        .and_then(|b| ids.iter().position(|other| *other == b))
        .unwrap_or(ids.len());
    ids.insert(at, id);
    let mut st = conn.prepare(update)?;
    for (position, other) in ids.iter().enumerate() {
        st.execute(params![position as i64, other])?;
    }
    Ok(())
}

/// Move a folder into `parent` (`None` = top level), before the sibling `before`.
pub fn move_folder(
    conn: &Connection,
    id: i64,
    parent: Option<i64>,
    before: Option<i64>,
) -> Result<(), Error> {
    if let Some(target) = parent
        && subtree(conn, id)?.contains(&target)
    {
        return Err(Error::InvalidInput(
            "a folder cannot go inside itself".into(),
        ));
    }
    let tx = conn.unchecked_transaction()?;
    tx.execute(
        "UPDATE bookmark_folders SET parent_id = ?1 WHERE id = ?2",
        params![parent, id],
    )?;
    renumber(
        &tx,
        "SELECT id FROM bookmark_folders WHERE parent_id IS ?1 ORDER BY position ASC, id ASC",
        "UPDATE bookmark_folders SET position = ?1 WHERE id = ?2",
        parent,
        id,
        before,
    )?;
    tx.commit()?;
    Ok(())
}

pub fn move_bookmark(
    conn: &Connection,
    id: i64,
    folder: i64,
    before: Option<i64>,
) -> Result<(), Error> {
    let tx = conn.unchecked_transaction()?;
    tx.execute(
        "UPDATE bookmarks SET folder_id = ?1 WHERE id = ?2",
        params![folder, id],
    )?;
    renumber(
        &tx,
        "SELECT id FROM bookmarks WHERE folder_id IS ?1 ORDER BY position ASC, id DESC",
        "UPDATE bookmarks SET position = ?1 WHERE id = ?2",
        Some(folder),
        id,
        before,
    )?;
    tx.commit()?;
    Ok(())
}

/// Delete those of `folders` that hold nothing, then their parents if that emptied them. The
/// default folder stays.
pub fn prune_empty_folders(conn: &Connection, folders: &[i64]) -> Result<(), Error> {
    let keep = ensure_default_folder(conn)?;
    let mut queue = folders.to_vec();
    while let Some(id) = queue.pop() {
        if id == keep {
            continue;
        }
        let row: Option<(Option<i64>, i64)> = conn
            .query_row(
                "SELECT parent_id,
                   (SELECT COUNT(*) FROM bookmarks WHERE folder_id = f.id)
                   + (SELECT COUNT(*) FROM bookmark_folders WHERE parent_id = f.id)
                 FROM bookmark_folders f WHERE id = ?1",
                params![id],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .ok();
        if let Some((parent, 0)) = row {
            conn.execute("DELETE FROM bookmark_folders WHERE id = ?1", params![id])?;
            queue.extend(parent);
        }
    }
    Ok(())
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
             WHERE b.folder_id IN (WITH RECURSIVE sub(id) AS (SELECT ?1 UNION SELECT c.id FROM bookmark_folders c JOIN sub ON c.parent_id = sub.id) SELECT id FROM sub)
             ORDER BY b.folder_id = ?1 DESC, b.folder_id ASC, b.position ASC, b.id DESC"
        }
        (Some(_), false) => {
            "SELECT b.id, b.folder_id, COALESCE(f.name, 'Bookmarks'), b.title, b.url, b.position, b.created_at, b.updated_at
             FROM bookmarks b LEFT JOIN bookmark_folders f ON f.id = b.folder_id
             WHERE b.folder_id IN (WITH RECURSIVE sub(id) AS (SELECT ?1 UNION SELECT c.id FROM bookmark_folders c JOIN sub ON c.parent_id = sub.id) SELECT id FROM sub)
               AND (lower(b.title) LIKE lower(?2) OR lower(b.url) LIKE lower(?2))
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
