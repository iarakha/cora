//! Release versions for the update check (FR-SET-07) and what the update banner remembers
//! between launches (FR-MENU-03).

use serde::{Deserialize, Serialize};
use std::{fs, io, path::Path};

/// The launch check runs at most this often.
pub const CHECK_EVERY_MS: i64 = 24 * 60 * 60 * 1000;

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct UpdateState {
    pub last_check_ms: i64,
    /// Release tag that was newer than this build when last asked.
    pub available: Option<String>,
    /// Release tag whose banner the user closed.
    pub dismissed: Option<String>,
}

impl UpdateState {
    pub fn load(path: &Path) -> Self {
        fs::read_to_string(path)
            .ok()
            .and_then(|raw| serde_json::from_str(&raw).ok())
            .unwrap_or_default()
    }

    pub fn save(&self, path: &Path) -> io::Result<()> {
        let tmp = path.with_extension("json.tmp");
        let json = serde_json::to_string_pretty(self)
            .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;
        fs::write(&tmp, json)?;
        fs::rename(tmp, path)
    }

    /// Whether the launch check should ask now. A clock set back does not block it for ever.
    pub fn due(&self, now_ms: i64) -> bool {
        now_ms < self.last_check_ms || now_ms - self.last_check_ms >= CHECK_EVERY_MS
    }

    /// The release the banner names: newer than this build and not closed by the user.
    pub fn banner(&self, current: &str) -> Option<&str> {
        let available = self.available.as_deref()?;
        (is_newer(available, current) == Some(true) && self.dismissed.as_deref() != Some(available))
            .then_some(available)
    }

    /// Close the banner until another release appears.
    pub fn dismiss(&mut self) {
        self.dismissed.clone_from(&self.available);
    }
}

/// "v1.2.3" or "1.2" as numbers; a pre-release suffix is ignored.
fn parts(version: &str) -> Option<[u64; 3]> {
    let core = version.trim().trim_start_matches(['v', 'V']);
    let core = core.split(['-', '+']).next()?;
    let mut out = [0; 3];
    let mut fields = core.split('.');
    for slot in &mut out {
        match fields.next() {
            Some(field) => *slot = field.parse().ok()?,
            None => break,
        }
    }
    fields.next().is_none().then_some(out)
}

/// `None` when either version cannot be read, so nothing is claimed about it.
pub fn is_newer(latest: &str, current: &str) -> Option<bool> {
    Some(parts(latest)? > parts(current)?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_banner_stays_closed_until_the_next_release() {
        let mut state = UpdateState {
            available: Some("v1.2.0".into()),
            ..UpdateState::default()
        };
        assert_eq!(state.banner("1.0.0"), Some("v1.2.0"));
        // This build already is that release.
        assert_eq!(state.banner("1.2.0"), None);
        state.dismiss();
        assert_eq!(state.banner("1.0.0"), None);
        state.available = Some("v1.3.0".into());
        assert_eq!(state.banner("1.0.0"), Some("v1.3.0"));
        state.available = None;
        assert_eq!(state.banner("1.0.0"), None);
    }

    #[test]
    fn checks_at_most_once_a_day() {
        let state = UpdateState {
            last_check_ms: CHECK_EVERY_MS * 10,
            ..UpdateState::default()
        };
        assert!(!state.due(CHECK_EVERY_MS * 10 + 1000));
        assert!(state.due(CHECK_EVERY_MS * 11));
        assert!(state.due(0), "a clock set back must not block the check");
        assert!(UpdateState::default().due(CHECK_EVERY_MS * 20000));
    }

    #[test]
    fn compares_numerically_and_admits_not_knowing() {
        assert_eq!(is_newer("v0.0.10", "0.0.9"), Some(true));
        assert_eq!(is_newer("1.0", "1.0.0"), Some(false));
        assert_eq!(is_newer("0.0.1", "0.0.2"), Some(false));
        assert_eq!(is_newer("v2.0.0-beta.1", "1.9.9"), Some(true));
        assert_eq!(is_newer("nightly", "1.0.0"), None);
        assert_eq!(is_newer("1.2.3.4", "1.0.0"), None);
    }
}
