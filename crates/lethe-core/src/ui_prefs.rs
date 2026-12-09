//! Minimal persisted UI layout preferences (`FR-TAB-09`).

use serde::{Deserialize, Serialize};
use std::{fs, io, path::Path};

pub const DEFAULT_SIDEBAR_WIDTH: u32 = 260;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct UiPrefs {
    pub sidebar_collapsed: bool,
    pub sidebar_width: u32,
}

impl Default for UiPrefs {
    fn default() -> Self {
        Self {
            sidebar_collapsed: false,
            sidebar_width: DEFAULT_SIDEBAR_WIDTH,
        }
    }
}

impl UiPrefs {
    pub fn normalized(mut self) -> Self {
        if self.sidebar_width == 0 {
            self.sidebar_width = DEFAULT_SIDEBAR_WIDTH;
        }
        self
    }
}

pub fn load_ui_prefs(path: &Path) -> UiPrefs {
    fs::read_to_string(path)
        .ok()
        .and_then(|raw| serde_json::from_str::<UiPrefs>(&raw).ok())
        .map(UiPrefs::normalized)
        .unwrap_or_default()
}

pub fn save_ui_prefs(path: &Path, prefs: &UiPrefs) -> io::Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let tmp = path.with_extension("json.tmp");
    let json = serde_json::to_string_pretty(&prefs.normalized())
        .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;
    fs::write(&tmp, json)?;
    fs::rename(tmp, path)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;

    #[test]
    fn roundtrip_and_missing_defaults() {
        let dir = std::env::temp_dir().join(format!("lethe-ui-prefs-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let file = dir.join("ui_prefs.json");

        let def = load_ui_prefs(&file);
        assert_eq!(def, UiPrefs::default());

        let updated = UiPrefs {
            sidebar_collapsed: true,
            sidebar_width: 260,
        };
        save_ui_prefs(&file, &updated).unwrap();
        assert_eq!(load_ui_prefs(&file), updated);

        let _ = fs::remove_dir_all(&dir);
    }
}
