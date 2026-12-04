//! SQLite store (docs/03 ADR-003). S4: session tabs only.
//! ponytail: single connection, no store thread yet (ADR-004); add when other tables land.

use std::path::Path;

use rusqlite::{Connection, params};

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("sqlite: {0}")]
    Sqlite(#[from] rusqlite::Error),
    #[error("integrity_check failed: {0}")]
    Integrity(String),
    #[error("unsupported schema version {0}")]
    Version(i64),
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

// Doc 03 schema plus `id` (UNIQUE) so callers can address tabs.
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

pub struct Store {
    conn: Connection,
}

impl Store {
    pub fn open(path: impl AsRef<Path>) -> Result<Self, Error> {
        let conn = Connection::open(path)?;
        // journal_mode returns a row, so use query_row.
        conn.query_row("PRAGMA journal_mode=WAL", [], |_| Ok(()))?;
        conn.execute_batch("PRAGMA foreign_keys=ON; PRAGMA synchronous=FULL;")?;
        let v: i64 = conn.query_row("PRAGMA user_version", [], |r| r.get(0))?;
        match v {
            0 => conn.execute_batch(&format!(
                "BEGIN; {MIGRATION_1} PRAGMA user_version=1; COMMIT;"
            ))?,
            1 => {}
            v => return Err(Error::Version(v)),
        }
        Ok(Self { conn })
    }

    /// Replace the stored session atomically; on error the old session stays.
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
        bad[4].id = bad[0].id; // duplicate id
        bad[4].url = "https://bad".into();
        assert!(s.save_session(&bad).is_err());
        assert_eq!(s.load_session().unwrap(), five());
    }

    #[test]
    fn reopen_file_is_idempotent() {
        let p = std::env::temp_dir().join(format!("cora-store-{}.db", std::process::id()));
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
}
