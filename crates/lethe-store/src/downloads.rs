//! Downloads persistence (FR-DL-01..04).

use crate::{Error, history::now_epoch_ms};
use rusqlite::{Connection, params};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DownloadState {
    Active,
    Paused,
    Completed,
    Failed,
    Cancelled,
}

impl DownloadState {
    fn as_str(self) -> &'static str {
        match self {
            Self::Active => "active",
            Self::Paused => "paused",
            Self::Completed => "completed",
            Self::Failed => "failed",
            Self::Cancelled => "cancelled",
        }
    }

    fn parse(s: &str) -> Self {
        match s {
            "active" => Self::Active,
            "paused" => Self::Paused,
            "completed" => Self::Completed,
            "failed" => Self::Failed,
            _ => Self::Cancelled,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DownloadEntry {
    pub id: i64,
    pub source_url: String,
    pub target_path: String,
    pub filename: String,
    pub total_bytes: Option<i64>,
    pub received_bytes: i64,
    pub state: DownloadState,
    pub error: Option<String>,
    pub started_at: i64,
    pub finished_at: Option<i64>,
}

pub fn record_started(
    conn: &Connection,
    source_url: &str,
    target_path: &str,
    filename: &str,
) -> Result<i64, Error> {
    let now = now_epoch_ms();
    conn.execute(
        "INSERT INTO downloads (source_url, target_path, filename, total_bytes, received_bytes, state, started_at)
         VALUES (?1, ?2, ?3, NULL, 0, 'active', ?4)",
        params![source_url, target_path, filename, now],
    )?;
    Ok(conn.last_insert_rowid())
}

pub fn record_failed_rejection(
    conn: &Connection,
    source_url: &str,
    filename: &str,
    reason: &str,
) -> Result<i64, Error> {
    let now = now_epoch_ms();
    conn.execute(
        "INSERT INTO downloads (source_url, target_path, filename, total_bytes, received_bytes, state, error, started_at, finished_at)
         VALUES (?1, '', ?2, NULL, 0, 'failed', ?3, ?4, ?4)",
        params![source_url, filename, reason, now],
    )?;
    Ok(conn.last_insert_rowid())
}

pub fn update_progress(
    conn: &Connection,
    id: i64,
    received_bytes: i64,
    total_bytes: Option<i64>,
) -> Result<(), Error> {
    conn.execute(
        "UPDATE downloads SET received_bytes = ?1, total_bytes = ?2 WHERE id = ?3",
        params![received_bytes, total_bytes, id],
    )?;
    Ok(())
}

pub fn mark_finished(
    conn: &Connection,
    id: i64,
    state: DownloadState,
    target_path: Option<&str>,
    error: Option<&str>,
) -> Result<(), Error> {
    let now = now_epoch_ms();
    if let Some(p) = target_path {
        conn.execute(
            "UPDATE downloads SET state = ?1, target_path = ?2, error = ?3, finished_at = ?4 WHERE id = ?5",
            params![state.as_str(), p, error, now, id],
        )?;
    } else {
        conn.execute(
            "UPDATE downloads SET state = ?1, error = ?2, finished_at = ?3 WHERE id = ?4",
            params![state.as_str(), error, now, id],
        )?;
    }
    Ok(())
}

/// Move an unfinished download between active and paused. `note` marks one that must restart.
pub fn set_state(
    conn: &Connection,
    id: i64,
    state: DownloadState,
    note: Option<&str>,
) -> Result<(), Error> {
    conn.execute(
        "UPDATE downloads SET state = ?1, error = ?2, finished_at = NULL WHERE id = ?3",
        params![state.as_str(), note, id],
    )?;
    Ok(())
}

pub fn set_target(conn: &Connection, id: i64, path: &str, filename: &str) -> Result<(), Error> {
    conn.execute(
        "UPDATE downloads SET target_path = ?1, filename = ?2 WHERE id = ?3",
        params![path, filename, id],
    )?;
    Ok(())
}

/// At launch nothing is running yet: rows still marked active were interrupted without resume data.
pub fn pause_interrupted(conn: &Connection, note: &str) -> Result<(), Error> {
    conn.execute(
        "UPDATE downloads SET state = 'paused', error = ?1 WHERE state = 'active'",
        params![note],
    )?;
    Ok(())
}

pub fn list_downloads(conn: &Connection) -> Result<Vec<DownloadEntry>, Error> {
    let mut st = conn.prepare(
        "SELECT id, source_url, target_path, filename, total_bytes, received_bytes, state, error, started_at, finished_at
         FROM downloads ORDER BY started_at DESC, id DESC LIMIT 100",
    )?;
    let iter = st.query_map([], |r| {
        let state_raw: String = r.get(6)?;
        Ok(DownloadEntry {
            id: r.get(0)?,
            source_url: r.get(1)?,
            target_path: r.get(2)?,
            filename: r.get(3)?,
            total_bytes: r.get(4)?,
            received_bytes: r.get(5)?,
            state: DownloadState::parse(&state_raw),
            error: r.get(7)?,
            started_at: r.get(8)?,
            finished_at: r.get(9)?,
        })
    })?;
    Ok(iter.collect::<Result<Vec<_>, _>>()?)
}

pub fn clear_completed(conn: &Connection) -> Result<(), Error> {
    conn.execute(
        "DELETE FROM downloads WHERE state IN ('completed', 'failed', 'cancelled')",
        [],
    )?;
    Ok(())
}

/// Drop finished downloads (completed, failed, cancelled) whose end time is before `cutoff_ms`.
/// Active and paused rows stay. Returns how many rows went; files on disk are not touched.
pub fn purge_finished_before(conn: &Connection, cutoff_ms: i64) -> Result<usize, Error> {
    Ok(conn.execute(
        "DELETE FROM downloads WHERE state IN ('completed', 'failed', 'cancelled')
         AND COALESCE(finished_at, started_at) < ?1",
        params![cutoff_ms],
    )?)
}

pub fn delete_download(conn: &Connection, id: i64) -> Result<(), Error> {
    conn.execute("DELETE FROM downloads WHERE id = ?1", params![id])?;
    Ok(())
}
