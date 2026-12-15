//! Browser profiles (FR-SET-10): the list, which one is active, and where each keeps its data.
//!
//! The default profile keeps using the existing data folder and WebKit's default data store, so
//! nobody loses cookies or history when they upgrade. Every other profile gets its own folder
//! (`profiles/<id>/lethe.db`) and its own persistent WebKit data store, named by the 16-byte id
//! (macOS 14 or later). Settings stay shared between profiles.

use serde::{Deserialize, Serialize};
use std::{
    fs,
    io::{Read, Write},
    path::{Path, PathBuf},
};

pub const DEFAULT_PROFILE_ID: &str = "default";
pub const DEFAULT_PROFILE_NAME: &str = "Default";
pub const MAX_PROFILE_NAME_CHARS: usize = 40;
pub const MAX_PROFILES: usize = 16;
const FILE_VERSION: u32 = 1;

/// Icons a profile can show instead of its first letter (U-24). The chrome draws them.
pub const PROFILE_ICONS: [&str; 16] = [
    "person",
    "briefcase",
    "home",
    "code",
    "terminal",
    "book",
    "music",
    "game",
    "heart",
    "star",
    "coffee",
    "globe",
    "flask",
    "leaf",
    "camera",
    "palette",
];
/// The first letter of the profile's name, as before U-24.
pub const PROFILE_LETTER: &str = "letter";
pub const PROFILE_COLORS: u8 = 8;

fn letter() -> String {
    PROFILE_LETTER.to_owned()
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Profile {
    pub id: String,
    pub name: String,
    pub created_at: i64,
    /// One of [`PROFILE_ICONS`] or [`PROFILE_LETTER`]; profiles from before U-24 show the letter.
    #[serde(default = "letter")]
    pub icon: String,
    /// One of the [`PROFILE_COLORS`] colors; `None` keeps the color picked from the id.
    #[serde(default)]
    pub color: Option<u8>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProfileList {
    #[serde(default)]
    version: u32,
    pub active: String,
    pub profiles: Vec<Profile>,
}

#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum ProfileError {
    #[error("profile name must be 1 to {MAX_PROFILE_NAME_CHARS} characters")]
    InvalidName,
    #[error("a profile with this name already exists")]
    DuplicateName,
    #[error("no more than {MAX_PROFILES} profiles")]
    TooMany,
    #[error("profile not found")]
    NotFound,
    #[error("the default profile cannot be deleted")]
    DeleteDefault,
    #[error("switch to another profile before deleting this one")]
    DeleteActive,
    #[error("that icon or color does not exist")]
    InvalidAppearance,
}

fn default_profile() -> Profile {
    Profile {
        id: DEFAULT_PROFILE_ID.into(),
        name: DEFAULT_PROFILE_NAME.into(),
        created_at: 0,
        icon: letter(),
        color: None,
    }
}

impl Default for ProfileList {
    fn default() -> Self {
        Self {
            version: FILE_VERSION,
            active: DEFAULT_PROFILE_ID.into(),
            profiles: vec![default_profile()],
        }
    }
}

/// An id is `default` or 32 lowercase hex digits. Anything else never reaches the file system.
pub fn is_valid_id(id: &str) -> bool {
    id == DEFAULT_PROFILE_ID
        || (id.len() == 32 && id.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f')))
}

/// 16 random bytes as hex, from the system random source.
pub fn new_profile_id() -> String {
    let mut bytes = [0u8; 16];
    let filled = fs::File::open("/dev/urandom")
        .and_then(|mut f| f.read_exact(&mut bytes))
        .is_ok();
    if !filled {
        // No random source: mix the clock and the process id. A collision is still rejected by
        // `create`, so the worst case is one retry.
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let mixed = nanos ^ (u128::from(std::process::id()) << 96);
        bytes = mixed.to_be_bytes();
    }
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// The WebKit data store identifier for a profile. `None` for the default profile, which uses
/// WebKit's default store, and for ids that are not valid.
pub fn data_store_identifier(id: &str) -> Option<[u8; 16]> {
    if id == DEFAULT_PROFILE_ID || !is_valid_id(id) {
        return None;
    }
    let mut out = [0u8; 16];
    for (i, slot) in out.iter_mut().enumerate() {
        *slot = u8::from_str_radix(id.get(i * 2..i * 2 + 2)?, 16).ok()?;
    }
    Some(out)
}

/// Folder that holds a profile's SQLite file. The default profile uses `base` itself.
pub fn profile_dir(base: &Path, id: &str) -> Option<PathBuf> {
    if id == DEFAULT_PROFILE_ID {
        Some(base.to_path_buf())
    } else if is_valid_id(id) {
        Some(base.join("profiles").join(id))
    } else {
        None
    }
}

fn clean_name(raw: &str) -> Result<String, ProfileError> {
    let name = raw.split_whitespace().collect::<Vec<_>>().join(" ");
    let count = name.chars().count();
    if count == 0 || count > MAX_PROFILE_NAME_CHARS || name.chars().any(char::is_control) {
        return Err(ProfileError::InvalidName);
    }
    Ok(name)
}

/// Another browser's profile name made into a Lethe one; `fallback` when nothing is left.
pub fn import_name(raw: &str, fallback: &str) -> String {
    let words = raw.split_whitespace().collect::<Vec<_>>().join(" ");
    let name: String = words
        .chars()
        .filter(|c| !c.is_control())
        .take(MAX_PROFILE_NAME_CHARS)
        .collect();
    let name = name.trim();
    if name.is_empty() {
        fallback.to_owned()
    } else {
        name.to_owned()
    }
}

impl ProfileList {
    /// Names are unique regardless of case, so this finds at most one.
    pub fn find_by_name(&self, name: &str) -> Option<&Profile> {
        let wanted = name.to_lowercase();
        self.profiles
            .iter()
            .find(|p| p.name.to_lowercase() == wanted)
    }

    /// Read `profiles.json`. A missing, unreadable or damaged file gives the default list; the
    /// default profile is always present and the active id always names an existing profile.
    pub fn load(path: &Path) -> Self {
        let parsed: Option<Self> = fs::read_to_string(path)
            .ok()
            .and_then(|raw| serde_json::from_str(&raw).ok());
        let mut list = parsed.unwrap_or_default();
        list.normalize();
        list
    }

    fn normalize(&mut self) {
        self.version = FILE_VERSION;
        self.profiles.retain(|p| is_valid_id(&p.id));
        let mut seen = std::collections::HashSet::new();
        self.profiles.retain(|p| seen.insert(p.id.clone()));
        if !self.profiles.iter().any(|p| p.id == DEFAULT_PROFILE_ID) {
            self.profiles.insert(0, default_profile());
        }
        if !self.profiles.iter().any(|p| p.id == self.active) {
            self.active = DEFAULT_PROFILE_ID.into();
        }
    }

    pub fn save_atomic(&self, path: &Path) -> std::io::Result<()> {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        let tmp = path.with_file_name(format!(".profiles.{}.tmp", std::process::id()));
        let body = serde_json::to_string_pretty(self)
            .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;
        let mut f = fs::File::create(&tmp)?;
        f.write_all(body.as_bytes())?;
        f.sync_all()?;
        fs::rename(&tmp, path)
    }

    pub fn get(&self, id: &str) -> Option<&Profile> {
        self.profiles.iter().find(|p| p.id == id)
    }

    /// The active profile. `normalize` guarantees it exists; the fallback keeps this total.
    pub fn active_id(&self) -> &str {
        if self.get(&self.active).is_some() {
            &self.active
        } else {
            DEFAULT_PROFILE_ID
        }
    }

    /// Add a profile. `id` must be fresh (`new_profile_id`); a taken or malformed id is refused.
    pub fn create(&mut self, name: &str, id: String, now_ms: i64) -> Result<Profile, ProfileError> {
        let name = clean_name(name)?;
        if self.profiles.len() >= MAX_PROFILES {
            return Err(ProfileError::TooMany);
        }
        if !is_valid_id(&id) || id == DEFAULT_PROFILE_ID || self.get(&id).is_some() {
            return Err(ProfileError::DuplicateName);
        }
        if self
            .profiles
            .iter()
            .any(|p| p.name.to_lowercase() == name.to_lowercase())
        {
            return Err(ProfileError::DuplicateName);
        }
        // A new profile shows a person in a color no other profile has, while one is free.
        let used: Vec<u8> = self.profiles.iter().filter_map(|p| p.color).collect();
        let color = (0..PROFILE_COLORS)
            .find(|c| !used.contains(c))
            .unwrap_or((self.profiles.len() % usize::from(PROFILE_COLORS)) as u8);
        let profile = Profile {
            id,
            name,
            created_at: now_ms,
            icon: "person".to_owned(),
            color: Some(color),
        };
        self.profiles.push(profile.clone());
        Ok(profile)
    }

    /// Change how a profile is shown: an icon (or the letter) and a color (U-24).
    pub fn set_appearance(&mut self, id: &str, icon: &str, color: u8) -> Result<(), ProfileError> {
        if (icon != PROFILE_LETTER && !PROFILE_ICONS.contains(&icon)) || color >= PROFILE_COLORS {
            return Err(ProfileError::InvalidAppearance);
        }
        let profile = self
            .profiles
            .iter_mut()
            .find(|p| p.id == id)
            .ok_or(ProfileError::NotFound)?;
        profile.icon = icon.to_owned();
        profile.color = Some(color);
        Ok(())
    }

    pub fn set_active(&mut self, id: &str) -> Result<(), ProfileError> {
        if self.get(id).is_none() {
            return Err(ProfileError::NotFound);
        }
        self.active = id.to_owned();
        Ok(())
    }

    /// Remove a profile from the list. The default and the active profile stay.
    pub fn delete(&mut self, id: &str) -> Result<Profile, ProfileError> {
        if id == DEFAULT_PROFILE_ID {
            return Err(ProfileError::DeleteDefault);
        }
        if id == self.active {
            return Err(ProfileError::DeleteActive);
        }
        let idx = self
            .profiles
            .iter()
            .position(|p| p.id == id)
            .ok_or(ProfileError::NotFound)?;
        Ok(self.profiles.remove(idx))
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;

    fn id(n: u8) -> String {
        format!("{n:02x}").repeat(16)
    }

    #[test]
    fn starts_with_default_and_validates_ids() {
        let list = ProfileList::default();
        assert_eq!(list.active, DEFAULT_PROFILE_ID);
        assert_eq!(list.profiles.len(), 1);
        assert!(is_valid_id("default"));
        assert!(is_valid_id(&id(0xab)));
        assert!(!is_valid_id("../etc"));
        assert!(!is_valid_id(&id(0xab).to_uppercase()));
        assert!(!is_valid_id(&id(0xab)[..31]));
        assert_eq!(new_profile_id().len(), 32);
        assert!(is_valid_id(&new_profile_id()));
    }

    #[test]
    fn create_checks_names_and_limits() {
        let mut list = ProfileList::default();
        let p = list.create("  Work   stuff ", id(1), 10).unwrap();
        assert_eq!(p.name, "Work stuff");
        assert_eq!(
            list.create("work STUFF", id(2), 11),
            Err(ProfileError::DuplicateName)
        );
        assert_eq!(
            list.create("default", id(3), 12),
            Err(ProfileError::DuplicateName)
        );
        assert_eq!(
            list.create("   ", id(4), 13),
            Err(ProfileError::InvalidName)
        );
        assert_eq!(
            list.create(&"x".repeat(41), id(5), 14),
            Err(ProfileError::InvalidName)
        );
        assert_eq!(
            list.create("Same id", id(1), 15),
            Err(ProfileError::DuplicateName)
        );
        for n in 10..40u8 {
            let _ = list.create(&format!("p{n}"), id(n), 0);
        }
        assert_eq!(list.profiles.len(), MAX_PROFILES);
        assert_eq!(
            list.create("one more", id(99), 0),
            Err(ProfileError::TooMany)
        );
    }

    #[test]
    fn imported_names_are_cleaned_and_matched_without_case() {
        assert_eq!(import_name("  Code;\n  work ", "x"), "Code; work");
        assert_eq!(import_name(" \u{7} ", "Dia profile 2"), "Dia profile 2");
        assert_eq!(import_name(&"a".repeat(60), "x").len(), 40);
        let mut list = ProfileList::default();
        list.create("Work", id(1), 1).unwrap();
        assert_eq!(list.find_by_name("WORK").map(|p| p.id.clone()), Some(id(1)));
        assert!(list.find_by_name("Home").is_none());
    }

    #[test]
    fn delete_refuses_default_and_active() {
        let mut list = ProfileList::default();
        list.create("Work", id(1), 1).unwrap();
        assert_eq!(
            list.delete(DEFAULT_PROFILE_ID),
            Err(ProfileError::DeleteDefault)
        );
        list.set_active(&id(1)).unwrap();
        assert_eq!(list.delete(&id(1)), Err(ProfileError::DeleteActive));
        assert_eq!(list.delete(&id(9)), Err(ProfileError::NotFound));
        list.set_active(DEFAULT_PROFILE_ID).unwrap();
        assert_eq!(list.delete(&id(1)).unwrap().name, "Work");
        assert_eq!(list.profiles.len(), 1);
        assert_eq!(list.set_active(&id(1)), Err(ProfileError::NotFound));
    }

    #[test]
    fn paths_and_store_ids_follow_the_profile_id() {
        let base = Path::new("/data");
        assert_eq!(profile_dir(base, "default"), Some(PathBuf::from("/data")));
        assert_eq!(
            profile_dir(base, &id(0xab)),
            Some(PathBuf::from(format!("/data/profiles/{}", id(0xab))))
        );
        assert_eq!(profile_dir(base, "../x"), None);
        assert_eq!(data_store_identifier("default"), None);
        assert_eq!(data_store_identifier("nope"), None);
        assert_eq!(data_store_identifier(&id(0xab)), Some([0xab; 16]));
    }

    #[test]
    fn file_round_trip_and_repair() {
        let dir = std::env::temp_dir().join(format!("lethe-profiles-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let path = dir.join("profiles.json");
        assert_eq!(ProfileList::load(&path), ProfileList::default());

        let mut list = ProfileList::default();
        list.create("Work", id(1), 5).unwrap();
        list.set_active(&id(1)).unwrap();
        list.save_atomic(&path).unwrap();
        assert_eq!(ProfileList::load(&path), list);

        // A damaged file falls back to the default list instead of failing start-up.
        fs::write(&path, "{ not json").unwrap();
        assert_eq!(ProfileList::load(&path), ProfileList::default());
        // An unknown active id and an unsafe id are repaired.
        fs::write(
            &path,
            format!(
                r#"{{"version":1,"active":"gone","profiles":[{{"id":"../x","name":"Bad","created_at":0}},{{"id":"{}","name":"Work","created_at":5}}]}}"#,
                id(1)
            ),
        )
        .unwrap();
        let repaired = ProfileList::load(&path);
        assert_eq!(repaired.active, DEFAULT_PROFILE_ID);
        assert_eq!(repaired.profiles.len(), 2);
        assert!(repaired.get(DEFAULT_PROFILE_ID).is_some());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn new_profiles_get_a_person_in_a_free_color_and_can_change_it() {
        let mut list = ProfileList::default();
        let a = list.create("Work", id(1), 1).unwrap();
        let b = list.create("Home", id(2), 2).unwrap();
        assert_eq!((a.icon.as_str(), a.color), ("person", Some(0)));
        assert_eq!(b.color, Some(1));
        list.set_appearance(&a.id, "code", 5).unwrap();
        let c = list.create("Play", id(3), 3).unwrap();
        assert_eq!(c.color, Some(0));
        assert_eq!(
            list.get(&a.id).map(|p| (p.icon.as_str(), p.color)),
            Some(("code", Some(5)))
        );
        assert_eq!(
            list.set_appearance(&a.id, "rocket", 1),
            Err(ProfileError::InvalidAppearance)
        );
        assert_eq!(
            list.set_appearance(&a.id, "letter", 8),
            Err(ProfileError::InvalidAppearance)
        );
        list.set_appearance(DEFAULT_PROFILE_ID, "letter", 2)
            .unwrap();
        let old: ProfileList = serde_json::from_str(
            r#"{"version":1,"active":"default","profiles":[{"id":"default","name":"Default","created_at":0}]}"#,
        )
        .unwrap();
        assert_eq!(old.profiles[0].icon, "letter");
        assert_eq!(old.profiles[0].color, None);
    }
}
