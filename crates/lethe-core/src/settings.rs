//! Schema-versioned user settings (`settings.toml`, schema v1, docs/03 §4.2).
//! Persisted atomically via temp file + rename so crashes never corrupt user config.

use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeMap,
    fs,
    io::Write,
    path::{Path, PathBuf},
};

pub const SETTINGS_SCHEMA_VERSION: u32 = 1;
pub const DEFAULT_SLEEP_AFTER_MINUTES: u32 = 30;
pub const MIN_SLEEP_AFTER_MINUTES: u32 = 1;
pub const MAX_SLEEP_AFTER_MINUTES: u32 = 1440;
pub const MAX_NEVER_SLEEP_SITES: usize = 200;
pub const DEFAULT_ARCHIVE_AFTER_DAYS: u32 = 7;
pub const MIN_ARCHIVE_AFTER_DAYS: u32 = 1;
pub const MAX_ARCHIVE_AFTER_DAYS: u32 = 365;
pub const MIN_SIDEBAR_WIDTH: u16 = 220;
pub const MAX_SIDEBAR_WIDTH: u16 = 360;
/// Icon-only sidebar (U-20): pins, tabs and tools as icons, names as tooltips.
pub const SIDEBAR_ICON_WIDTH: u16 = 84;

/// A stored or dragged sidebar width as one the sidebar can take: the icon width, or 220 to 360.
pub fn normalize_sidebar_width(w: u16) -> u16 {
    if w == SIDEBAR_ICON_WIDTH {
        w
    } else {
        w.clamp(MIN_SIDEBAR_WIDTH, MAX_SIDEBAR_WIDTH)
    }
}
pub const DEFAULT_SIDEBAR_WIDTH: u16 = 260;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StartupBehavior {
    Restore,
    Newtab,
    Home,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OpenLinksIn {
    NewTab,
    CurrentTab,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Density {
    Comfortable,
    Compact,
}

/// Where the address bar lives (FR-SET-14, FR-NAV-09). The address bar and navigation buttons always sit in the
/// header above the page now; `Sidebar` stays only so an older settings file still parses (it is read as `Top`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AddressBarPosition {
    Sidebar,
    Top,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SidebarAutoHide {
    Never,
    OnHover,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TabCloseBehavior {
    Next,
    Previous,
    None,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GeneralSettings {
    pub startup: StartupBehavior,
    pub home_page: String,
    pub open_links_in: OpenLinksIn,
    pub spellcheck: bool,
    pub language: String,
    pub onboarding_done: bool,
    /// Page views can be inspected with the Web Inspector (U-17). Off by default.
    #[serde(default)]
    pub developer_mode: bool,
}

impl Default for GeneralSettings {
    fn default() -> Self {
        Self {
            startup: StartupBehavior::Restore,
            home_page: crate::DEFAULT_HOME_URL.into(),
            open_links_in: OpenLinksIn::NewTab,
            spellcheck: true,
            language: "system".into(),
            onboarding_done: false,
            developer_mode: false,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SearchSettings {
    pub default_engine: String,
    pub suggestions: bool,
}

impl Default for SearchSettings {
    fn default() -> Self {
        Self {
            default_engine: "google".into(),
            suggestions: true,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AppearanceSettings {
    pub sidebar_width: u16,
    pub sidebar_collapsed: bool,
    pub density: Density,
    pub address_bar_position: AddressBarPosition,
    pub show_full_url: bool,
}

impl Default for AppearanceSettings {
    fn default() -> Self {
        Self {
            sidebar_width: DEFAULT_SIDEBAR_WIDTH,
            sidebar_collapsed: false,
            density: Density::Comfortable,
            address_bar_position: AddressBarPosition::Top,
            show_full_url: true,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SidebarSettings {
    pub auto_hide: SidebarAutoHide,
    pub close_behavior: TabCloseBehavior,
    /// A link to another site clicked in a pinned tab opens in a new tab (FR-SET-05).
    pub pinned_links_new_tab: bool,
    /// Unpinned tabs unused for this many days move to Archived tabs (FR-TAB-16).
    pub archive_after_days: u32,
    /// Ask before closing several tabs at once (FR-TAB-17).
    pub confirm_close_many_tabs: bool,
    /// A playing video moves to Picture in Picture when you switch away from its tab, and back
    /// when you return (U-16). Off by default.
    #[serde(default)]
    pub auto_pip: bool,
}

impl Default for SidebarSettings {
    fn default() -> Self {
        Self {
            auto_hide: SidebarAutoHide::Never,
            close_behavior: TabCloseBehavior::Next,
            pinned_links_new_tab: true,
            archive_after_days: DEFAULT_ARCHIVE_AFTER_DAYS,
            confirm_close_many_tabs: true,
            auto_pip: false,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PrivacySettings {
    pub content_blocking: bool,
    pub https_first: bool,
    /// Opt-in crash reports (FR-SEC-08); never on unless the user turns it on.
    pub crash_reports: bool,
    /// Block video ads on YouTube while "Block trackers and ads" is on (U-18).
    #[serde(default = "default_true")]
    pub block_youtube_ads: bool,
}

fn default_true() -> bool {
    true
}

impl PrivacySettings {
    /// YouTube ads are blocked only while the blocker itself is on.
    pub fn youtube_ads_blocked(&self) -> bool {
        self.content_blocking && self.block_youtube_ads
    }
}

impl Default for PrivacySettings {
    fn default() -> Self {
        Self {
            content_blocking: true,
            https_first: true,
            crash_reports: false,
            block_youtube_ads: true,
        }
    }
}

/// Performance section (FR-SET-09): time-based tab sleep (FR-TAB-13) and its exceptions (FR-TAB-14).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PerformanceSettings {
    /// Show a tab's memory use when the pointer rests on it (FR-SET-09).
    pub memory_on_hover: bool,
    pub sleep_enabled: bool,
    pub sleep_after_minutes: u32,
    /// Normalized hosts; a host also covers its subdomains (see `sleep::normalize_site`).
    pub never_sleep: Vec<String>,
    pub keep_localhost_awake: bool,
    /// Sleep background tabs when macOS runs short of memory (FR-TAB-12). Separate from the
    /// time-based sleep above.
    pub discard_on_pressure: bool,
}

impl Default for PerformanceSettings {
    fn default() -> Self {
        Self {
            memory_on_hover: true,
            sleep_enabled: true,
            sleep_after_minutes: DEFAULT_SLEEP_AFTER_MINUTES,
            never_sleep: Vec::new(),
            keep_localhost_awake: true,
            discard_on_pressure: true,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DownloadSettings {
    pub directory: String,
    pub warn_executables: bool,
    /// Show a save dialog for every download instead of using `directory` (FR-SET-11).
    pub ask_each_time: bool,
    /// Show a toast when a download finishes. Failures are always reported.
    pub notify_on_complete: bool,
    /// Remove finished downloads from the list after `DOWNLOAD_LIST_RETENTION_DAYS` days.
    /// Only the list entry goes; the file on disk is never touched.
    pub cleanup_list: bool,
}

/// How long finished downloads stay in the list when cleanup is on (FR-SET-11).
pub const DOWNLOAD_LIST_RETENTION_DAYS: i64 = 30;

impl Default for DownloadSettings {
    fn default() -> Self {
        Self {
            directory: "~/Downloads".into(),
            warn_executables: true,
            ask_each_time: false,
            notify_on_complete: true,
            cleanup_list: false,
        }
    }
}

impl DownloadSettings {
    /// Absolute download folder: `~` and `~/x` expand against `home`; a relative path or an
    /// empty home yields `None` so callers fall back to `~/Downloads` or refuse.
    pub fn resolve_directory(&self, home: &std::path::Path) -> Option<std::path::PathBuf> {
        let raw = self.directory.trim();
        let path = if raw == "~" {
            home.to_path_buf()
        } else if let Some(rest) = raw.strip_prefix("~/") {
            home.join(rest)
        } else {
            std::path::PathBuf::from(raw)
        };
        path.is_absolute().then_some(path)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct UpdateSettings {
    pub check_enabled: bool,
}

/// What a site that was never answered gets for camera, microphone and location (U-27 Sites).
/// Off asks, as before; on refuses without asking. A site's own answer always wins.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct SiteDefaults {
    pub block_camera: bool,
    pub block_microphone: bool,
    pub block_location: bool,
    /// Zoom, in percent, for every site without its own (U-27). 100 by default.
    #[serde(default = "default_zoom_pct")]
    pub default_zoom: u16,
}

/// The zoom choices offered for the default zoom, in percent.
pub const ZOOM_LEVELS: [u16; 13] = [50, 67, 75, 80, 90, 100, 110, 125, 150, 175, 200, 250, 300];

fn default_zoom_pct() -> u16 {
    100
}

impl Default for SiteDefaults {
    fn default() -> Self {
        Self {
            block_camera: false,
            block_microphone: false,
            block_location: false,
            default_zoom: default_zoom_pct(),
        }
    }
}

impl SiteDefaults {
    /// The default zoom as a page zoom factor (1.0 is 100%).
    pub fn default_zoom_factor(&self) -> f64 {
        f64::from(normalize_zoom_pct(self.default_zoom)) / 100.0
    }
}

/// A zoom percentage kept within what pages accept (50 to 300).
pub fn normalize_zoom_pct(pct: u16) -> u16 {
    pct.clamp(50, 300)
}

/// Password manager choices (FR-SEC-07). No secrets are kept here.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PasswordSettings {
    /// Whether a submitted login is offered for saving. Filling saved ones is not affected.
    pub offer_to_save: bool,
    /// Origins the user answered "Never" for.
    pub never_save: Vec<String>,
}

impl Default for PasswordSettings {
    fn default() -> Self {
        Self {
            offer_to_save: true,
            never_save: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Settings {
    pub schema_version: u32,
    pub general: GeneralSettings,
    pub search: SearchSettings,
    pub appearance: AppearanceSettings,
    pub sidebar: SidebarSettings,
    pub privacy: PrivacySettings,
    pub performance: PerformanceSettings,
    pub downloads: DownloadSettings,
    pub updates: UpdateSettings,
    #[serde(default)]
    pub passwords: PasswordSettings,
    #[serde(default)]
    pub sites: SiteDefaults,
    pub shortcuts: BTreeMap<String, String>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            schema_version: SETTINGS_SCHEMA_VERSION,
            general: GeneralSettings::default(),
            search: SearchSettings::default(),
            appearance: AppearanceSettings::default(),
            sidebar: SidebarSettings::default(),
            privacy: PrivacySettings::default(),
            performance: PerformanceSettings::default(),
            downloads: DownloadSettings::default(),
            updates: UpdateSettings::default(),
            passwords: PasswordSettings::default(),
            sites: SiteDefaults::default(),
            shortcuts: BTreeMap::new(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LoadResult {
    pub settings: Settings,
    pub warnings: Vec<String>,
    pub read_only_future_schema: Option<u32>,
}

#[derive(Debug, thiserror::Error)]
pub enum SettingsError {
    #[error("settings io error: {0}")]
    Io(#[from] std::io::Error),
    #[error("settings file uses newer schema version {0}; opened read-only")]
    UnsupportedSchemaVersion(u32),
}

impl Settings {
    /// Load `settings.toml` with migration/clamping rules from docs/03 §4.2.
    pub fn load(path: &Path) -> Result<LoadResult, SettingsError> {
        let Ok(raw) = fs::read_to_string(path) else {
            return Ok(LoadResult {
                settings: Self::default(),
                warnings: Vec::new(),
                read_only_future_schema: None,
            });
        };
        Ok(Self::from_toml_str(&raw))
    }

    pub fn from_toml_str(raw: &str) -> LoadResult {
        let mut settings = Self::default();
        let mut warnings = Vec::new();
        let mut section = String::new();
        let mut found_schema_version = None;

        for (line_no, raw_line) in raw.lines().enumerate() {
            let line = strip_comment(raw_line).trim();
            if line.is_empty() {
                continue;
            }
            if line.starts_with('[') && line.ends_with(']') {
                section = line[1..line.len() - 1].trim().to_owned();
                continue;
            }
            let Some((k, v)) = line.split_once('=') else {
                warnings.push(format!("line {}: ignored malformed entry", line_no + 1));
                continue;
            };
            let key = k.trim();
            let val = v.trim();
            if section.is_empty() && key == "schema_version" {
                match val.parse::<u32>() {
                    Ok(v) => found_schema_version = Some(v),
                    Err(_) => warnings.push("invalid schema_version; using 1".into()),
                }
                continue;
            }
            apply_kv(&mut settings, &section, key, val, &mut warnings);
        }

        if let Some(v) = found_schema_version
            && v > SETTINGS_SCHEMA_VERSION
        {
            return LoadResult {
                settings: Self::default(),
                warnings: vec![format!(
                    "unsupported schema_version {v}; read-only defaults"
                )],
                read_only_future_schema: Some(v),
            };
        }

        LoadResult {
            settings,
            warnings,
            read_only_future_schema: None,
        }
    }

    /// Serialize to canonical `settings.toml`.
    pub fn to_toml_string(&self) -> String {
        let mut out = format!("schema_version = {}\n\n", SETTINGS_SCHEMA_VERSION);
        out.push_str("[general]\n");
        out.push_str(&format!(
            "startup = \"{}\"\n",
            match self.general.startup {
                StartupBehavior::Restore => "restore",
                StartupBehavior::Newtab => "newtab",
                StartupBehavior::Home => "home",
            }
        ));
        out.push_str(&format!(
            "home_page = {}\n",
            quote_toml(&self.general.home_page)
        ));
        out.push_str(&format!(
            "open_links_in = \"{}\"\n",
            match self.general.open_links_in {
                OpenLinksIn::NewTab => "new_tab",
                OpenLinksIn::CurrentTab => "current_tab",
            }
        ));
        out.push_str(&format!("spellcheck = {}\n", self.general.spellcheck));
        out.push_str(&format!(
            "developer_mode = {}\n",
            self.general.developer_mode
        ));
        out.push_str(&format!(
            "language = {}\n",
            quote_toml(&self.general.language)
        ));
        out.push_str(&format!(
            "onboarding_done = {}\n\n",
            self.general.onboarding_done
        ));

        out.push_str("[search]\n");
        out.push_str(&format!(
            "default_engine = {}\n",
            quote_toml(&self.search.default_engine)
        ));
        out.push_str(&format!("suggestions = {}\n\n", self.search.suggestions));

        out.push_str("[appearance]\n");
        out.push_str(&format!(
            "sidebar_width = {}\n",
            normalize_sidebar_width(self.appearance.sidebar_width)
        ));
        out.push_str(&format!(
            "sidebar_collapsed = {}\n",
            self.appearance.sidebar_collapsed
        ));
        out.push_str(&format!(
            "density = \"{}\"\n",
            match self.appearance.density {
                Density::Comfortable => "comfortable",
                Density::Compact => "compact",
            }
        ));
        out.push_str(&format!(
            "address_bar_position = \"{}\"\n",
            match self.appearance.address_bar_position {
                AddressBarPosition::Sidebar => "sidebar",
                AddressBarPosition::Top => "top",
            }
        ));
        out.push_str(&format!(
            "show_full_url = {}\n\n",
            self.appearance.show_full_url
        ));

        out.push_str("[sidebar]\n");
        out.push_str(&format!(
            "auto_hide = \"{}\"\n",
            match self.sidebar.auto_hide {
                SidebarAutoHide::Never => "never",
                SidebarAutoHide::OnHover => "on_hover",
            }
        ));
        out.push_str(&format!(
            "pinned_links_new_tab = {}\n",
            self.sidebar.pinned_links_new_tab
        ));
        out.push_str(&format!("auto_pip = {}\n", self.sidebar.auto_pip));
        out.push_str(&format!(
            "close_behavior = \"{}\"\n",
            match self.sidebar.close_behavior {
                TabCloseBehavior::Next => "next",
                TabCloseBehavior::Previous => "previous",
                TabCloseBehavior::None => "none",
            }
        ));
        out.push_str(&format!(
            "archive_after_days = {}\n",
            self.sidebar
                .archive_after_days
                .clamp(MIN_ARCHIVE_AFTER_DAYS, MAX_ARCHIVE_AFTER_DAYS)
        ));
        out.push_str(&format!(
            "confirm_close_many_tabs = {}\n\n",
            self.sidebar.confirm_close_many_tabs
        ));

        out.push_str("[privacy]\n");
        out.push_str(&format!(
            "content_blocking = {}\n",
            self.privacy.content_blocking
        ));
        out.push_str(&format!("https_first = {}\n", self.privacy.https_first));
        out.push_str(&format!(
            "block_youtube_ads = {}\n",
            self.privacy.block_youtube_ads
        ));
        out.push_str(&format!(
            "crash_reports = {}\n\n",
            self.privacy.crash_reports
        ));

        out.push_str("[passwords]\n");
        out.push_str(&format!(
            "offer_to_save = {}\n",
            self.passwords.offer_to_save
        ));
        out.push_str(&format!(
            "never_save = {}\n\n",
            serde_json::to_string(&self.passwords.never_save).unwrap_or_else(|_| "[]".into())
        ));

        out.push_str("[sites]\n");
        out.push_str(&format!("block_camera = {}\n", self.sites.block_camera));
        out.push_str(&format!(
            "block_microphone = {}\n",
            self.sites.block_microphone
        ));
        out.push_str(&format!("block_location = {}\n", self.sites.block_location));
        out.push_str(&format!("default_zoom = {}\n\n", self.sites.default_zoom));

        out.push_str("[performance]\n");
        out.push_str(&format!(
            "memory_on_hover = {}\n",
            self.performance.memory_on_hover
        ));
        out.push_str(&format!(
            "sleep_enabled = {}\n",
            self.performance.sleep_enabled
        ));
        out.push_str(&format!(
            "sleep_after_minutes = {}\n",
            self.performance
                .sleep_after_minutes
                .clamp(MIN_SLEEP_AFTER_MINUTES, MAX_SLEEP_AFTER_MINUTES)
        ));
        out.push_str(&format!(
            "never_sleep = {}\n",
            serde_json::to_string(&self.performance.never_sleep).unwrap_or_else(|_| "[]".into())
        ));
        out.push_str(&format!(
            "keep_localhost_awake = {}\n",
            self.performance.keep_localhost_awake
        ));
        out.push_str(&format!(
            "discard_on_pressure = {}\n\n",
            self.performance.discard_on_pressure
        ));

        out.push_str("[downloads]\n");
        out.push_str(&format!(
            "directory = {}\n",
            quote_toml(&self.downloads.directory)
        ));
        out.push_str(&format!(
            "warn_executables = {}\n",
            self.downloads.warn_executables
        ));
        out.push_str(&format!(
            "ask_each_time = {}\n",
            self.downloads.ask_each_time
        ));
        out.push_str(&format!(
            "notify_on_complete = {}\n",
            self.downloads.notify_on_complete
        ));
        out.push_str(&format!(
            "cleanup_list = {}\n\n",
            self.downloads.cleanup_list
        ));

        out.push_str("[updates]\n");
        out.push_str(&format!("check_enabled = {}\n", self.updates.check_enabled));

        if !self.shortcuts.is_empty() {
            out.push_str("\n[shortcuts]\n");
            for (k, v) in &self.shortcuts {
                if is_safe_key(k) {
                    out.push_str(&format!("{k} = {}\n", quote_toml(v)));
                }
            }
        }
        out
    }

    /// Atomic write (temp file in same directory + sync + rename).
    pub fn save_atomic(&self, path: &Path) -> Result<(), SettingsError> {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        let tmp = temp_sibling(path);
        let body = self.to_toml_string();
        let mut f = fs::File::create(&tmp)?;
        f.write_all(body.as_bytes())?;
        f.sync_all()?;
        fs::rename(&tmp, path)?;
        Ok(())
    }
}

fn temp_sibling(path: &Path) -> PathBuf {
    let name = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("settings.toml");
    path.with_file_name(format!(".{name}.{}.tmp", std::process::id()))
}

fn strip_comment(line: &str) -> &str {
    let mut in_quotes = false;
    let mut escaped = false;
    for (idx, ch) in line.char_indices() {
        if escaped {
            escaped = false;
            continue;
        }
        if ch == '\\' && in_quotes {
            escaped = true;
        } else if ch == '"' {
            in_quotes = !in_quotes;
        } else if ch == '#' && !in_quotes {
            return &line[..idx];
        }
    }
    line
}

fn unquote_toml(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.starts_with('"') && trimmed.ends_with('"') && trimmed.len() >= 2 {
        serde_json::from_str::<String>(trimmed).ok()
    } else {
        None
    }
}

fn quote_toml(raw: &str) -> String {
    serde_json::to_string(raw).unwrap_or_else(|_| "\"\"".into())
}

fn parse_bool(raw: &str) -> Option<bool> {
    match raw.trim() {
        "true" => Some(true),
        "false" => Some(false),
        _ => None,
    }
}

fn is_safe_key(k: &str) -> bool {
    !k.is_empty()
        && k.len() <= 64
        && k.chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-'))
}

fn apply_kv(s: &mut Settings, section: &str, key: &str, val: &str, warnings: &mut Vec<String>) {
    match (section, key) {
        ("general", "startup") => match unquote_toml(val).as_deref() {
            Some("restore") => s.general.startup = StartupBehavior::Restore,
            Some("newtab") => s.general.startup = StartupBehavior::Newtab,
            Some("home") => s.general.startup = StartupBehavior::Home,
            _ => warnings.push("invalid general.startup; using default".into()),
        },
        ("general", "home_page") => {
            if let Some(v) = unquote_toml(val).filter(|v| !v.trim().is_empty() && v.len() <= 2048) {
                s.general.home_page = v;
            } else {
                warnings.push("invalid general.home_page; using default".into());
            }
        }
        ("general", "open_links_in") => match unquote_toml(val).as_deref() {
            Some("new_tab") => s.general.open_links_in = OpenLinksIn::NewTab,
            Some("current_tab") => s.general.open_links_in = OpenLinksIn::CurrentTab,
            _ => warnings.push("invalid general.open_links_in; using default".into()),
        },
        ("general", "developer_mode") => match parse_bool(val) {
            Some(b) => s.general.developer_mode = b,
            None => warnings.push("invalid general.developer_mode; using default".into()),
        },
        ("general", "spellcheck") => match parse_bool(val) {
            Some(b) => s.general.spellcheck = b,
            None => warnings.push("invalid general.spellcheck; using default".into()),
        },
        ("general", "language") => {
            if let Some(v) = unquote_toml(val).filter(|v| !v.is_empty() && v.len() <= 32) {
                s.general.language = v;
            }
        }
        ("general", "onboarding_done") => {
            if let Some(b) = parse_bool(val) {
                s.general.onboarding_done = b;
            }
        }
        ("search", "default_engine") => {
            if let Some(v) = unquote_toml(val).filter(|v| !v.is_empty() && v.len() <= 64) {
                s.search.default_engine = v;
            }
        }
        ("search", "suggestions") => {
            if let Some(b) = parse_bool(val) {
                s.search.suggestions = b;
            }
        }
        ("appearance", "sidebar_width") => match val.parse::<u16>() {
            Ok(w)
                if w == SIDEBAR_ICON_WIDTH
                    || (MIN_SIDEBAR_WIDTH..=MAX_SIDEBAR_WIDTH).contains(&w) =>
            {
                s.appearance.sidebar_width = w;
            }
            _ => {
                warnings.push("appearance.sidebar_width out of range; using 260".into());
                s.appearance.sidebar_width = DEFAULT_SIDEBAR_WIDTH;
            }
        },
        ("appearance", "sidebar_collapsed") => {
            if let Some(b) = parse_bool(val) {
                s.appearance.sidebar_collapsed = b;
            }
        }
        ("appearance", "density") => match unquote_toml(val).as_deref() {
            Some("comfortable") => s.appearance.density = Density::Comfortable,
            Some("compact") => s.appearance.density = Density::Compact,
            _ => warnings.push("invalid appearance.density; using default".into()),
        },
        ("appearance", "address_bar_position") => match unquote_toml(val).as_deref() {
            Some("sidebar") | Some("top") => {
                s.appearance.address_bar_position = AddressBarPosition::Top;
            }
            _ => warnings.push("invalid appearance.address_bar_position; using top".into()),
        },
        ("appearance", "show_full_url") => {
            if let Some(b) = parse_bool(val) {
                s.appearance.show_full_url = b;
            }
        }
        ("sidebar", "auto_hide") => match unquote_toml(val).as_deref() {
            Some("never") => s.sidebar.auto_hide = SidebarAutoHide::Never,
            // "Always collapsed" was removed; files that still have it keep the sidebar hidden with peek.
            Some("on_hover") | Some("always") => s.sidebar.auto_hide = SidebarAutoHide::OnHover,
            _ => match parse_bool(val) {
                Some(false) => s.sidebar.auto_hide = SidebarAutoHide::Never,
                Some(true) => s.sidebar.auto_hide = SidebarAutoHide::OnHover,
                None => warnings.push("invalid sidebar.auto_hide; using default".into()),
            },
        },
        ("sidebar", "auto_pip") => match parse_bool(val) {
            Some(b) => s.sidebar.auto_pip = b,
            None => warnings.push("invalid sidebar.auto_pip; using default".into()),
        },
        ("sidebar", "pinned_links_new_tab") => {
            if let Some(b) = parse_bool(val) {
                s.sidebar.pinned_links_new_tab = b;
            }
        }
        ("sidebar", "close_behavior") => match unquote_toml(val).as_deref() {
            Some("next") => s.sidebar.close_behavior = TabCloseBehavior::Next,
            Some("previous") => s.sidebar.close_behavior = TabCloseBehavior::Previous,
            Some("none") => s.sidebar.close_behavior = TabCloseBehavior::None,
            _ => warnings.push("invalid sidebar.close_behavior; using default".into()),
        },
        ("sidebar", "confirm_close_many_tabs") => {
            if let Some(b) = parse_bool(val) {
                s.sidebar.confirm_close_many_tabs = b;
            }
        }
        ("sidebar", "archive_after_days") => match val.parse::<u32>() {
            Ok(d) if (MIN_ARCHIVE_AFTER_DAYS..=MAX_ARCHIVE_AFTER_DAYS).contains(&d) => {
                s.sidebar.archive_after_days = d;
            }
            _ => {
                warnings.push("sidebar.archive_after_days out of range; using 7".into());
                s.sidebar.archive_after_days = DEFAULT_ARCHIVE_AFTER_DAYS;
            }
        },
        ("privacy", "content_blocking") => {
            if let Some(b) = parse_bool(val) {
                s.privacy.content_blocking = b;
            }
        }
        ("privacy", "block_youtube_ads") => match parse_bool(val) {
            Some(b) => s.privacy.block_youtube_ads = b,
            None => warnings.push("invalid privacy.block_youtube_ads; using default".into()),
        },
        ("privacy", "https_first") => {
            if let Some(b) = parse_bool(val) {
                s.privacy.https_first = b;
            }
        }
        ("privacy", "crash_reports") => {
            if let Some(b) = parse_bool(val) {
                s.privacy.crash_reports = b;
            }
        }
        ("passwords", "offer_to_save") => {
            if let Some(b) = parse_bool(val) {
                s.passwords.offer_to_save = b;
            }
        }
        ("passwords", "never_save") => match serde_json::from_str::<Vec<String>>(val) {
            Ok(list) => {
                s.passwords.never_save = list
                    .iter()
                    .filter_map(|o| crate::passwords::origin_of(o))
                    .collect();
            }
            Err(_) => warnings.push("invalid passwords.never_save; using empty list".into()),
        },
        ("sites", "block_camera") => {
            if let Some(b) = parse_bool(val) {
                s.sites.block_camera = b;
            }
        }
        ("sites", "block_microphone") => {
            if let Some(b) = parse_bool(val) {
                s.sites.block_microphone = b;
            }
        }
        ("sites", "default_zoom") => match val.trim().parse::<u16>() {
            Ok(v) => s.sites.default_zoom = normalize_zoom_pct(v),
            Err(_) => warnings.push("invalid sites.default_zoom; using default".into()),
        },
        ("sites", "block_location") => {
            if let Some(b) = parse_bool(val) {
                s.sites.block_location = b;
            }
        }
        ("performance", "memory_on_hover") => {
            if let Some(b) = parse_bool(val) {
                s.performance.memory_on_hover = b;
            }
        }
        ("performance", "sleep_enabled") => {
            if let Some(b) = parse_bool(val) {
                s.performance.sleep_enabled = b;
            }
        }
        ("performance", "sleep_after_minutes") => match val.parse::<u32>() {
            Ok(m) if (MIN_SLEEP_AFTER_MINUTES..=MAX_SLEEP_AFTER_MINUTES).contains(&m) => {
                s.performance.sleep_after_minutes = m;
            }
            _ => {
                warnings.push("performance.sleep_after_minutes out of range; using 30".into());
                s.performance.sleep_after_minutes = DEFAULT_SLEEP_AFTER_MINUTES;
            }
        },
        ("performance", "never_sleep") => match serde_json::from_str::<Vec<String>>(val) {
            Ok(list) => s.performance.never_sleep = crate::sleep::normalize_site_list(&list),
            Err(_) => warnings.push("invalid performance.never_sleep; using empty list".into()),
        },
        ("performance", "discard_on_pressure") => {
            if let Some(b) = parse_bool(val) {
                s.performance.discard_on_pressure = b;
            }
        }
        ("performance", "keep_localhost_awake") => {
            if let Some(b) = parse_bool(val) {
                s.performance.keep_localhost_awake = b;
            }
        }
        ("downloads", "directory") => {
            if let Some(v) = unquote_toml(val).filter(|v| !v.is_empty() && v.len() <= 512) {
                s.downloads.directory = v;
            }
        }
        ("downloads", "warn_executables") => {
            if let Some(b) = parse_bool(val) {
                s.downloads.warn_executables = b;
            }
        }
        ("downloads", "ask_each_time") => {
            if let Some(b) = parse_bool(val) {
                s.downloads.ask_each_time = b;
            }
        }
        ("downloads", "notify_on_complete") => {
            if let Some(b) = parse_bool(val) {
                s.downloads.notify_on_complete = b;
            }
        }
        ("downloads", "cleanup_list") => {
            if let Some(b) = parse_bool(val) {
                s.downloads.cleanup_list = b;
            }
        }
        ("updates", "check_enabled") => {
            if let Some(b) = parse_bool(val) {
                s.updates.check_enabled = b;
            }
        }
        ("shortcuts", k) if is_safe_key(k) => {
            if let Some(v) = unquote_toml(val).filter(|v| v.len() <= 64) {
                s.shortcuts.insert(k.to_owned(), v);
            }
        }
        _ => warnings.push(format!("unknown setting [{section}] {key}")),
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn roundtrip_and_atomic_save() {
        let mut s = Settings::default();
        s.general.startup = StartupBehavior::Home;
        s.general.onboarding_done = true;
        s.appearance.sidebar_width = 300;
        s.appearance.density = Density::Compact;
        s.appearance.address_bar_position = AddressBarPosition::Top;
        s.appearance.show_full_url = false;
        s.sidebar.auto_hide = SidebarAutoHide::OnHover;
        s.privacy.https_first = false;
        s.privacy.crash_reports = true;
        s.passwords.offer_to_save = false;
        s.sidebar.pinned_links_new_tab = false;
        s.sidebar.close_behavior = TabCloseBehavior::Previous;
        s.passwords.never_save = vec!["https://example.com".into()];
        s.sites.block_camera = true;
        s.sites.block_location = true;
        s.shortcuts.insert("new_tab".into(), "Cmd+T".into());

        let path =
            std::env::temp_dir().join(format!("lethe-settings-test-{}.toml", std::process::id()));
        let _ = fs::remove_file(&path);
        s.save_atomic(&path).unwrap();
        let loaded = Settings::load(&path).unwrap();
        assert!(loaded.warnings.is_empty());
        assert_eq!(loaded.settings, s);
        let _ = fs::remove_file(&path);
    }

    #[test]
    fn download_settings_roundtrip_and_directory_resolution() {
        let mut s = Settings::default();
        assert!(!s.downloads.ask_each_time);
        assert!(s.downloads.notify_on_complete);
        assert!(!s.downloads.cleanup_list);
        s.downloads.directory = "/Volumes/Work/dl".into();
        s.downloads.ask_each_time = true;
        s.downloads.notify_on_complete = false;
        s.downloads.cleanup_list = true;
        let back = Settings::from_toml_str(&s.to_toml_string());
        assert!(back.warnings.is_empty(), "{:?}", back.warnings);
        assert_eq!(back.settings.downloads, s.downloads);

        let home = std::path::Path::new("/Users/a");
        let mut d = DownloadSettings::default();
        assert_eq!(
            d.resolve_directory(home),
            Some(std::path::PathBuf::from("/Users/a/Downloads"))
        );
        d.directory = "relative/dir".into();
        assert_eq!(d.resolve_directory(home), None);
        d.directory = "/tmp/x".into();
        assert_eq!(
            d.resolve_directory(home),
            Some(std::path::PathBuf::from("/tmp/x"))
        );
    }

    #[test]
    fn confirm_close_many_tabs_defaults_on_and_roundtrips() {
        assert!(Settings::default().sidebar.confirm_close_many_tabs);
        let mut s = Settings::default();
        s.sidebar.confirm_close_many_tabs = false;
        let path =
            std::env::temp_dir().join(format!("lethe-confirm-test-{}.toml", std::process::id()));
        s.save_atomic(&path).unwrap();
        assert!(
            !Settings::load(&path)
                .unwrap()
                .settings
                .sidebar
                .confirm_close_many_tabs
        );
        // An older file without the key keeps the default.
        let old = Settings::from_toml_str("[sidebar]\nauto_hide = \"never\"\n");
        assert!(old.settings.sidebar.confirm_close_many_tabs);
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn developer_mode_is_off_by_default_and_roundtrips() {
        assert!(!Settings::default().general.developer_mode);
        let mut s = Settings::default();
        s.general.developer_mode = true;
        let back = Settings::from_toml_str(&s.to_toml_string());
        assert!(back.settings.general.developer_mode);
        let bad = Settings::from_toml_str("[general]\ndeveloper_mode = \"yes\"\n");
        assert!(!bad.settings.general.developer_mode);
        assert!(!bad.warnings.is_empty());
    }

    #[test]
    fn default_zoom_roundtrips_and_clamps() {
        let mut s = Settings::default();
        assert_eq!(s.sites.default_zoom, 100);
        assert!((s.sites.default_zoom_factor() - 1.0).abs() < f64::EPSILON);
        s.sites.default_zoom = 125;
        let back = Settings::from_toml_str(&s.to_toml_string()).settings;
        assert_eq!(back.sites.default_zoom, 125);
        let wild = Settings::from_toml_str("[sites]\ndefault_zoom = 900\n").settings;
        assert_eq!(wild.sites.default_zoom, 300);
        let bad = Settings::from_toml_str("[sites]\ndefault_zoom = big\n");
        assert_eq!(bad.settings.sites.default_zoom, 100);
        assert!(ZOOM_LEVELS.contains(&100));
    }

    #[test]
    fn youtube_ads_follow_the_blocker() {
        let mut s = Settings::default();
        assert!(s.privacy.youtube_ads_blocked());
        s.privacy.content_blocking = false;
        assert!(!s.privacy.youtube_ads_blocked());
        s.privacy.content_blocking = true;
        s.privacy.block_youtube_ads = false;
        let back = Settings::from_toml_str(&s.to_toml_string()).settings;
        assert!(!back.privacy.block_youtube_ads);
        // An older file without the key keeps it on.
        let old = Settings::from_toml_str("[privacy]\ncontent_blocking = true\n").settings;
        assert!(old.privacy.youtube_ads_blocked());
    }

    #[test]
    fn auto_pip_is_off_by_default_and_roundtrips() {
        assert!(!Settings::default().sidebar.auto_pip);
        let mut s = Settings::default();
        s.sidebar.auto_pip = true;
        assert!(
            Settings::from_toml_str(&s.to_toml_string())
                .settings
                .sidebar
                .auto_pip
        );
    }

    #[test]
    fn removed_always_collapsed_value_keeps_hover_peek() {
        let old = Settings::from_toml_str("[sidebar]\nauto_hide = \"always\"\n");
        assert_eq!(old.settings.sidebar.auto_hide, SidebarAutoHide::OnHover);
        assert!(old.warnings.is_empty());
    }

    #[test]
    fn archive_after_days_default_roundtrip_and_range() {
        assert_eq!(Settings::default().sidebar.archive_after_days, 7);
        let mut s = Settings::default();
        s.sidebar.archive_after_days = 30;
        let path =
            std::env::temp_dir().join(format!("lethe-arch-test-{}.toml", std::process::id()));
        s.save_atomic(&path).unwrap();
        assert_eq!(
            Settings::load(&path)
                .unwrap()
                .settings
                .sidebar
                .archive_after_days,
            30
        );
        fs::write(
            &path,
            "schema_version = 1\n[sidebar]\narchive_after_days = 0\n",
        )
        .unwrap();
        let loaded = Settings::load(&path).unwrap();
        assert_eq!(loaded.settings.sidebar.archive_after_days, 7);
        assert!(!loaded.warnings.is_empty());
        let _ = fs::remove_file(&path);
    }

    #[test]
    fn address_bar_defaults_and_invalid_value() {
        let d = Settings::default();
        assert_eq!(d.appearance.address_bar_position, AddressBarPosition::Top);
        assert!(d.appearance.show_full_url);

        let path =
            std::env::temp_dir().join(format!("lethe-addr-test-{}.toml", std::process::id()));
        fs::write(
            &path,
            "schema_version = 1\n[appearance]\naddress_bar_position = \"bottom\"\n",
        )
        .unwrap();
        let loaded = Settings::load(&path).unwrap();
        assert_eq!(
            loaded.settings.appearance.address_bar_position,
            AddressBarPosition::Top
        );
        assert!(!loaded.warnings.is_empty());

        // An older file that still says "sidebar" is read as the header position, without a warning.
        fs::write(
            &path,
            "schema_version = 1\n[appearance]\naddress_bar_position = \"sidebar\"\n",
        )
        .unwrap();
        let legacy = Settings::load(&path).unwrap();
        assert_eq!(
            legacy.settings.appearance.address_bar_position,
            AddressBarPosition::Top
        );
        assert!(legacy.warnings.is_empty());
        let _ = fs::remove_file(&path);
    }

    #[test]
    fn performance_defaults_roundtrip_and_clamp() {
        let d = Settings::default();
        assert!(d.performance.sleep_enabled);
        assert_eq!(d.performance.sleep_after_minutes, 30);
        assert!(d.performance.never_sleep.is_empty());
        assert!(d.performance.keep_localhost_awake);

        let mut s = Settings::default();
        s.performance.sleep_enabled = false;
        s.performance.sleep_after_minutes = 5;
        s.performance.never_sleep = vec!["music.example.com".into(), "meet.example.org".into()];
        s.performance.keep_localhost_awake = false;
        s.performance.discard_on_pressure = false;
        let res = Settings::from_toml_str(&s.to_toml_string());
        assert!(res.warnings.is_empty());
        assert_eq!(res.settings.performance, s.performance);

        let bad = Settings::from_toml_str(
            "schema_version = 1\n[performance]\nsleep_after_minutes = 0\nnever_sleep = [\"Example.COM\", \"not a host\", \"example.com\"]\n",
        );
        assert_eq!(bad.settings.performance.sleep_after_minutes, 30);
        assert_eq!(bad.settings.performance.never_sleep, vec!["example.com"]);
        assert_eq!(bad.warnings.len(), 1);
    }

    #[test]
    fn future_schema_opens_read_only_defaults() {
        let res = Settings::from_toml_str("schema_version = 99\n[general]\nspellcheck = false\n");
        assert_eq!(res.read_only_future_schema, Some(99));
        assert_eq!(res.settings, Settings::default());
    }

    #[test]
    fn sidebar_width_keeps_icon_mode_and_clamps_the_rest() {
        assert_eq!(
            normalize_sidebar_width(SIDEBAR_ICON_WIDTH),
            SIDEBAR_ICON_WIDTH
        );
        assert_eq!(normalize_sidebar_width(100), MIN_SIDEBAR_WIDTH);
        assert_eq!(normalize_sidebar_width(500), MAX_SIDEBAR_WIDTH);
        assert_eq!(normalize_sidebar_width(300), 300);
        let res = Settings::from_toml_str("schema_version = 1\n[appearance]\nsidebar_width = 84\n");
        assert_eq!(res.settings.appearance.sidebar_width, SIDEBAR_ICON_WIDTH);
        assert!(res.warnings.is_empty());
        let mut s = Settings::default();
        s.appearance.sidebar_width = SIDEBAR_ICON_WIDTH;
        let back = Settings::from_toml_str(&s.to_toml_string());
        assert_eq!(back.settings.appearance.sidebar_width, SIDEBAR_ICON_WIDTH);
    }

    #[test]
    fn unknown_keys_and_out_of_range_fall_back_safely() {
        let res = Settings::from_toml_str(
            "schema_version = 1\n[appearance]\nsidebar_width = 999\nfoo = \"bar\"\n",
        );
        assert_eq!(res.settings.appearance.sidebar_width, DEFAULT_SIDEBAR_WIDTH);
        assert_eq!(res.warnings.len(), 2);
    }

    #[test]
    fn crash_reports_are_off_by_default_and_the_policy_text_matches() {
        assert!(!Settings::default().privacy.crash_reports);
        let policy = include_str!("../../../PRIVACY.md");
        let interface = include_str!("../../../chrome/panels.js");
        for line in policy
            .lines()
            .filter(|l| !l.is_empty() && !l.starts_with("# "))
        {
            let text = line.trim_start_matches("## ").replace('"', "\\\"");
            assert!(interface.contains(&text), "missing in panels.js: {line}");
        }
    }
}
