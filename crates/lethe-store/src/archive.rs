//! Archived tabs (FR-TAB-16) and the per-tab last-used clock that decides when a tab is archived.

use crate::Error;
use rusqlite::{Connection, OptionalExtension, params};
use serde::Serialize;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ArchivedTab {
    pub id: i64,
    pub url: String,
    pub title: String,
    pub archived_at: i64,
}

pub(crate) fn archive_tab(
    conn: &Connection,
    url: &str,
    title: &str,
    now_ms: i64,
) -> Result<i64, Error> {
    if url.trim().is_empty() {
        return Err(Error::InvalidInput("archived tab needs a url".into()));
    }
    conn.execute(
        "INSERT INTO archived_tabs (url,title,archived_at) VALUES (?,?,?)",
        params![url, title, now_ms],
    )?;
    Ok(conn.last_insert_rowid())
}

/// Newest first; `query` matches title or URL, case-insensitive. Nothing is ever deleted here.
pub(crate) fn list_archived(
    conn: &Connection,
    query: &str,
    limit: usize,
) -> Result<Vec<ArchivedTab>, Error> {
    let q = query.trim();
    let pattern = format!(
        "%{}%",
        q.replace('\\', "\\\\")
            .replace('%', "\\%")
            .replace('_', "\\_")
    );
    let mut st = conn.prepare(
        "SELECT id,url,title,archived_at FROM archived_tabs
         WHERE (?1 = '' OR title LIKE ?2 ESCAPE '\\' OR url LIKE ?2 ESCAPE '\\')
         ORDER BY archived_at DESC, id DESC LIMIT ?3",
    )?;
    let rows = st.query_map(params![q, pattern, limit as i64], |r| {
        Ok(ArchivedTab {
            id: r.get(0)?,
            url: r.get(1)?,
            title: r.get(2)?,
            archived_at: r.get(3)?,
        })
    })?;
    Ok(rows.collect::<Result<_, _>>()?)
}

pub(crate) fn count_archived(conn: &Connection) -> Result<i64, Error> {
    Ok(conn.query_row("SELECT COUNT(*) FROM archived_tabs", [], |r| r.get(0))?)
}

/// Restore: return the row and remove it from the archive in one step.
pub(crate) fn take_archived(conn: &Connection, id: i64) -> Result<Option<ArchivedTab>, Error> {
    let row = conn
        .query_row(
            "SELECT id,url,title,archived_at FROM archived_tabs WHERE id=?",
            [id],
            |r| {
                Ok(ArchivedTab {
                    id: r.get(0)?,
                    url: r.get(1)?,
                    title: r.get(2)?,
                    archived_at: r.get(3)?,
                })
            },
        )
        .optional()?;
    if row.is_some() {
        conn.execute("DELETE FROM archived_tabs WHERE id=?", [id])?;
    }
    Ok(row)
}

/// Replace the saved last-used clocks; index = session position.
pub(crate) fn save_activity(conn: &Connection, last_active_ms: &[i64]) -> Result<(), Error> {
    let tx = conn.unchecked_transaction()?;
    tx.execute("DELETE FROM session_activity", [])?;
    {
        let mut st =
            tx.prepare("INSERT INTO session_activity (position,last_active_ms) VALUES (?,?)")?;
        for (pos, ms) in last_active_ms.iter().enumerate() {
            st.execute(params![pos as i64, ms])?;
        }
    }
    Ok(tx.commit()?)
}

pub(crate) fn load_activity(conn: &Connection) -> Result<Vec<(i64, i64)>, Error> {
    let mut st =
        conn.prepare("SELECT position,last_active_ms FROM session_activity ORDER BY position")?;
    let rows = st.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?;
    Ok(rows.collect::<Result<_, _>>()?)
}
