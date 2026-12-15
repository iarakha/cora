//! Per-site permissions, zoom, content blocker exceptions, search engines, and favorites.

use crate::{Error, history::now_epoch_ms};
use rusqlite::{Connection, params};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PermissionKind {
    Camera,
    Microphone,
    Location,
    Notifications,
}

impl PermissionKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Camera => "camera",
            Self::Microphone => "microphone",
            Self::Location => "location",
            Self::Notifications => "notifications",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "camera" => Some(Self::Camera),
            "microphone" => Some(Self::Microphone),
            "location" => Some(Self::Location),
            "notifications" => Some(Self::Notifications),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PermissionDecision {
    Ask,
    Allow,
    Block,
}

impl PermissionDecision {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Ask => "ask",
            Self::Allow => "allow",
            Self::Block => "block",
        }
    }

    pub fn parse(s: &str) -> Self {
        match s {
            "allow" => Self::Allow,
            "block" => Self::Block,
            _ => Self::Ask,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SitePermissionRow {
    pub permission: PermissionKind,
    pub decision: PermissionDecision,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SearchEngine {
    pub id: i64,
    pub name: String,
    pub keyword: String,
    pub url_template: String,
    pub is_default: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FavoriteTile {
    pub id: i64,
    pub title: String,
    pub url: String,
    pub position: i64,
}

pub fn set_permission(
    conn: &Connection,
    origin: &str,
    permission: PermissionKind,
    decision: PermissionDecision,
) -> Result<(), Error> {
    if origin.trim().is_empty() {
        return Err(Error::InvalidInput("empty origin".into()));
    }
    if decision == PermissionDecision::Ask {
        conn.execute(
            "DELETE FROM site_permissions WHERE origin = ?1 AND permission = ?2",
            params![origin.trim(), permission.as_str()],
        )?;
        return Ok(());
    }
    conn.execute(
        "INSERT INTO site_permissions (origin, permission, decision, updated_at)
         VALUES (?1, ?2, ?3, ?4)
         ON CONFLICT(origin, permission) DO UPDATE SET decision = excluded.decision, updated_at = excluded.updated_at",
        params![origin.trim(), permission.as_str(), decision.as_str(), now_epoch_ms()],
    )?;
    Ok(())
}

/// Answers given to sites embedded in `top`, as (storage key, permission). The key of an
/// embedded site is "<its origin>^<top origin>".
pub fn list_embedded_permissions(
    conn: &Connection,
    top: &str,
) -> Result<Vec<(String, PermissionKind)>, Error> {
    let mut st = conn.prepare(
        "SELECT origin, permission FROM site_permissions
         WHERE instr(origin, '^') > 0 AND substr(origin, instr(origin, '^') + 1) = ?1
         ORDER BY origin, permission",
    )?;
    let rows = st.query_map(params![top], |r| {
        Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?))
    })?;
    let rows = rows.collect::<Result<Vec<_>, _>>()?;
    Ok(rows
        .into_iter()
        .filter_map(|(origin, kind)| PermissionKind::parse(&kind).map(|k| (origin, k)))
        .collect())
}

pub fn list_permissions(conn: &Connection, origin: &str) -> Result<Vec<SitePermissionRow>, Error> {
    let mut out = vec![
        SitePermissionRow {
            permission: PermissionKind::Camera,
            decision: PermissionDecision::Ask,
        },
        SitePermissionRow {
            permission: PermissionKind::Microphone,
            decision: PermissionDecision::Ask,
        },
        SitePermissionRow {
            permission: PermissionKind::Location,
            decision: PermissionDecision::Ask,
        },
        SitePermissionRow {
            permission: PermissionKind::Notifications,
            decision: PermissionDecision::Ask,
        },
    ];
    let mut st =
        conn.prepare("SELECT permission, decision FROM site_permissions WHERE origin = ?1")?;
    let iter = st.query_map(params![origin.trim()], |r| {
        let p: String = r.get(0)?;
        let d: String = r.get(1)?;
        Ok((p, d))
    })?;
    for row in iter {
        let (p, d) = row?;
        if let Some(kind) = PermissionKind::parse(&p)
            && let Some(slot) = out.iter_mut().find(|item| item.permission == kind)
        {
            slot.decision = PermissionDecision::parse(&d);
        }
    }
    Ok(out)
}

pub fn get_site_zoom(conn: &Connection, origin: &str) -> Result<f64, Error> {
    let z: Option<f64> = conn
        .query_row(
            "SELECT zoom FROM site_zoom WHERE origin = ?1",
            params![origin.trim()],
            |r| r.get(0),
        )
        .ok();
    Ok(z.unwrap_or(1.0).clamp(0.25, 5.0))
}

/// A site in Settings > Sites: its origin, the answers that are not Ask, and its own zoom (`None`
/// when it follows the default zoom).
pub type ChangedSite = (String, Vec<SitePermissionRow>, Option<f64>);

/// The zoom saved for `origin`, or `None` when it uses the default zoom.
pub fn get_saved_site_zoom(conn: &Connection, origin: &str) -> Result<Option<f64>, Error> {
    let z: Option<f64> = conn
        .query_row(
            "SELECT zoom FROM site_zoom WHERE origin = ?1",
            params![origin.trim()],
            |r| r.get(0),
        )
        .ok();
    Ok(z.map(|z| z.clamp(0.25, 5.0)))
}

pub fn set_site_zoom(conn: &Connection, origin: &str, zoom: f64) -> Result<f64, Error> {
    set_site_zoom_from(conn, origin, zoom, 1.0)
}

/// Save `zoom` for `origin`; a zoom equal to `default` (Settings > Sites) is not saved, so the site
/// follows the default when it changes.
pub fn set_site_zoom_from(
    conn: &Connection,
    origin: &str,
    zoom: f64,
    default: f64,
) -> Result<f64, Error> {
    let clean = zoom.clamp(0.25, 5.0);
    if (clean - default).abs() < 0.001 {
        conn.execute(
            "DELETE FROM site_zoom WHERE origin = ?1",
            params![origin.trim()],
        )?;
        return Ok(clean);
    }
    conn.execute(
        "INSERT INTO site_zoom (origin, zoom) VALUES (?1, ?2)
         ON CONFLICT(origin) DO UPDATE SET zoom = excluded.zoom",
        params![origin.trim(), clean],
    )?;
    Ok(clean)
}

pub fn is_blocker_exempt(conn: &Connection, host: &str) -> Result<bool, Error> {
    let exists: Option<String> = conn
        .query_row(
            "SELECT host FROM content_block_exceptions WHERE host = ?1",
            params![host.trim().to_ascii_lowercase()],
            |r| r.get(0),
        )
        .ok();
    Ok(exists.is_some())
}

pub fn set_blocker_exempt(conn: &Connection, host: &str, exempt: bool) -> Result<(), Error> {
    let clean = host.trim().to_ascii_lowercase();
    if clean.is_empty() {
        return Ok(());
    }
    if exempt {
        conn.execute(
            "INSERT OR IGNORE INTO content_block_exceptions (host) VALUES (?1)",
            params![clean],
        )?;
    } else {
        conn.execute(
            "DELETE FROM content_block_exceptions WHERE host = ?1",
            params![clean],
        )?;
    }
    Ok(())
}

/// Sites with a stored answer or zoom (U-27 Sites): (origin, answers that are not Ask, own zoom).
/// Answers given to embedded sites ("<embedded>^<top>") are left to Site info.
pub fn list_changed_sites(conn: &Connection) -> Result<Vec<ChangedSite>, Error> {
    let mut st = conn.prepare(
        "SELECT origin FROM site_permissions WHERE instr(origin, '^') = 0
         UNION SELECT origin FROM site_zoom
         ORDER BY 1",
    )?;
    let origins = st
        .query_map([], |r| r.get::<_, String>(0))?
        .collect::<Result<Vec<_>, _>>()?;
    let mut out = Vec::with_capacity(origins.len());
    for origin in origins {
        let answers = list_permissions(conn, &origin)?
            .into_iter()
            .filter(|r| r.decision != PermissionDecision::Ask)
            .collect();
        let zoom = get_saved_site_zoom(conn, &origin)?;
        out.push((origin, answers, zoom));
    }
    Ok(out)
}

/// Forget every answer and the zoom of one site, embedded answers under it included.
pub fn reset_site(conn: &Connection, origin: &str) -> Result<(), Error> {
    let origin = origin.trim();
    conn.execute(
        "DELETE FROM site_permissions
         WHERE origin = ?1 OR (instr(origin, '^') > 0 AND substr(origin, instr(origin, '^') + 1) = ?1)",
        params![origin],
    )?;
    conn.execute("DELETE FROM site_zoom WHERE origin = ?1", params![origin])?;
    Ok(())
}

pub fn list_blocker_exceptions(conn: &Connection) -> Result<Vec<String>, Error> {
    let mut st = conn.prepare("SELECT host FROM content_block_exceptions ORDER BY host ASC")?;
    let iter = st.query_map([], |r| r.get::<_, String>(0))?;
    Ok(iter.collect::<Result<Vec<_>, _>>()?)
}

pub fn ensure_default_search_engines(conn: &Connection) -> Result<(), Error> {
    let count: i64 = conn.query_row("SELECT COUNT(*) FROM search_engines", [], |r| r.get(0))?;
    if count > 0 {
        return Ok(());
    }
    let seeds = [
        (
            "Google",
            "google",
            "https://www.google.com/search?q={searchTerms}",
            1,
        ),
        (
            "DuckDuckGo",
            "duckduckgo",
            "https://duckduckgo.com/?q={searchTerms}",
            0,
        ),
        ("Kagi", "kagi", "https://kagi.com/search?q={searchTerms}", 0),
        (
            "Startpage",
            "startpage",
            "https://www.startpage.com/sp/search?query={searchTerms}",
            0,
        ),
    ];
    for (name, keyword, tpl, def) in seeds {
        conn.execute(
            "INSERT INTO search_engines (name, keyword, url_template, is_default) VALUES (?1, ?2, ?3, ?4)",
            params![name, keyword, tpl, def],
        )?;
    }
    Ok(())
}

pub fn list_search_engines(conn: &Connection) -> Result<Vec<SearchEngine>, Error> {
    ensure_default_search_engines(conn)?;
    let mut st = conn.prepare(
        "SELECT id, name, COALESCE(keyword, ''), url_template, is_default
         FROM search_engines ORDER BY id ASC",
    )?;
    let iter = st.query_map([], |r| {
        Ok(SearchEngine {
            id: r.get(0)?,
            name: r.get(1)?,
            keyword: r.get(2)?,
            url_template: r.get(3)?,
            is_default: r.get(4)?,
        })
    })?;
    Ok(iter.collect::<Result<Vec<_>, _>>()?)
}

pub fn add_custom_search_engine(
    conn: &Connection,
    name: &str,
    url_template: &str,
) -> Result<SearchEngine, Error> {
    let clean_name = name.trim();
    let clean_tpl = url_template.trim();
    if clean_name.is_empty()
        || !clean_tpl.starts_with("https://")
        || !clean_tpl.contains("{searchTerms}")
    {
        return Err(Error::InvalidInput(
            "Search engine needs name, https:// URL, and {searchTerms}".into(),
        ));
    }
    let keyword: String = clean_name
        .chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .collect::<String>()
        .to_ascii_lowercase();
    let kw = if keyword.is_empty() {
        format!("custom-{}", now_epoch_ms())
    } else {
        keyword
    };
    conn.execute(
        "INSERT INTO search_engines (name, keyword, url_template, is_default) VALUES (?1, ?2, ?3, 0)",
        params![clean_name, kw, clean_tpl],
    )?;
    let id = conn.last_insert_rowid();
    Ok(SearchEngine {
        id,
        name: clean_name.to_owned(),
        keyword: kw,
        url_template: clean_tpl.to_owned(),
        is_default: false,
    })
}

pub fn set_default_search_engine(conn: &Connection, keyword: &str) -> Result<(), Error> {
    ensure_default_search_engines(conn)?;
    conn.execute("UPDATE search_engines SET is_default = 0", [])?;
    let updated = conn.execute(
        "UPDATE search_engines SET is_default = 1 WHERE keyword = ?1",
        params![keyword.trim()],
    )?;
    if updated == 0 {
        conn.execute(
            "UPDATE search_engines SET is_default = 1 WHERE keyword = 'google'",
            [],
        )?;
    }
    Ok(())
}

pub fn default_search_template(conn: &Connection) -> String {
    let _ = ensure_default_search_engines(conn);
    conn.query_row(
        "SELECT url_template FROM search_engines WHERE is_default = 1 LIMIT 1",
        [],
        |r| r.get(0),
    )
    .unwrap_or_else(|_| "https://www.google.com/search?q={searchTerms}".into())
}

pub fn list_favorites(conn: &Connection) -> Result<Vec<FavoriteTile>, Error> {
    let mut st = conn
        .prepare("SELECT id, title, url, position FROM favorites ORDER BY position ASC LIMIT 6")?;
    let iter = st.query_map([], |r| {
        Ok(FavoriteTile {
            id: r.get(0)?,
            title: r.get(1)?,
            url: r.get(2)?,
            position: r.get(3)?,
        })
    })?;
    Ok(iter.collect::<Result<Vec<_>, _>>()?)
}

pub fn save_favorites(conn: &Connection, tiles: &[FavoriteTile]) -> Result<(), Error> {
    conn.execute("DELETE FROM favorites", [])?;
    let mut st =
        conn.prepare("INSERT INTO favorites (title, url, position) VALUES (?1, ?2, ?3)")?;
    for (idx, tile) in tiles.iter().take(6).enumerate() {
        st.execute(params![tile.title.trim(), tile.url.trim(), idx as i64])?;
    }
    Ok(())
}
