//! Persistent browsing history (FR-HIS-01..03).

use crate::Error;
use rusqlite::{Connection, params};
use serde::{Deserialize, Serialize};
use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HistoryEntry {
    pub id: i64,
    pub url: String,
    pub title: String,
    pub visited_at: i64,
    pub visit_count: i64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ClearRange {
    Hour,
    Day,
    Week,
    All,
}

impl ClearRange {
    pub fn cutoff_ms(self, now_ms: i64) -> Option<i64> {
        let delta = match self {
            Self::Hour => 3_600_000,
            Self::Day => 86_400_000,
            Self::Week => 7 * 86_400_000,
            Self::All => return None,
        };
        Some(now_ms.saturating_sub(delta))
    }
}

pub fn now_epoch_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| i64::try_from(d.as_millis()).unwrap_or(i64::MAX))
}

pub fn record_visit(
    conn: &Connection,
    url: &str,
    title: &str,
    visited_at: i64,
) -> Result<(), Error> {
    let trimmed = url.trim();
    if trimmed.is_empty()
        || trimmed.len() > 2048
        || trimmed == "about:blank"
        || trimmed.starts_with("lethe://")
        || trimmed.starts_with("cora://")
    {
        return Ok(());
    }
    let clean_title = if title.trim().is_empty() {
        trimmed
    } else {
        title.trim()
    };
    let existing: Option<(i64, i64)> = conn
        .query_row(
            "SELECT id, visit_count FROM history WHERE url = ?1 ORDER BY visited_at DESC LIMIT 1",
            params![trimmed],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .ok();
    match existing {
        Some((id, count)) => {
            conn.execute(
                "UPDATE history SET title = ?1, visited_at = ?2, visit_count = ?3 WHERE id = ?4",
                params![clean_title, visited_at, count + 1, id],
            )?;
        }
        None => {
            conn.execute(
                "INSERT INTO history (url, title, visited_at, visit_count) VALUES (?1, ?2, ?3, 1)",
                params![trimmed, clean_title, visited_at],
            )?;
        }
    }
    Ok(())
}

pub fn query_history(
    conn: &Connection,
    query: &str,
    limit: usize,
) -> Result<Vec<HistoryEntry>, Error> {
    let needle = query.trim();
    let lim = i64::try_from(limit.min(500)).unwrap_or(200);
    let mut rows = Vec::new();
    if needle.is_empty() {
        let mut st = conn.prepare(
            "SELECT id, url, title, visited_at, visit_count
             FROM history ORDER BY visited_at DESC LIMIT ?1",
        )?;
        let iter = st.query_map(params![lim], row_to_entry)?;
        for item in iter {
            rows.push(item?);
        }
    } else {
        let pattern = format!("%{needle}%");
        let mut st = conn.prepare(
            "SELECT id, url, title, visited_at, visit_count
             FROM history
             WHERE lower(url) LIKE lower(?1) OR lower(title) LIKE lower(?1)
             ORDER BY visited_at DESC LIMIT ?2",
        )?;
        let iter = st.query_map(params![pattern, lim], row_to_entry)?;
        for item in iter {
            rows.push(item?);
        }
    }
    Ok(rows)
}

pub fn delete_entry(conn: &Connection, id: i64) -> Result<(), Error> {
    conn.execute("DELETE FROM history WHERE id = ?1", params![id])?;
    Ok(())
}

pub fn clear_range(conn: &Connection, range: ClearRange, now_ms: i64) -> Result<usize, Error> {
    let deleted = match range.cutoff_ms(now_ms) {
        Some(cutoff) => conn.execute(
            "DELETE FROM history WHERE visited_at >= ?1",
            params![cutoff],
        )?,
        None => conn.execute("DELETE FROM history", [])?,
    };
    Ok(deleted)
}

fn row_to_entry(r: &rusqlite::Row<'_>) -> rusqlite::Result<HistoryEntry> {
    Ok(HistoryEntry {
        id: r.get(0)?,
        url: r.get(1)?,
        title: r.get(2)?,
        visited_at: r.get(3)?,
        visit_count: r.get(4)?,
    })
}
