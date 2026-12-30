//! Chrome <-> core IPC contract (docs/03 §2.4.1).

use crate::palette::{AutocompleteMatch, PaletteAction, PaletteGroup};
use crate::passwords::Secret;
use serde::{Deserialize, Serialize};
use thiserror::Error;

pub const PROTOCOL_VERSION: u8 = 1;
pub const MAX_IPC_BYTES: usize = 64 * 1024;

/// Integer identifier for an open tab.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct TabId(pub u64);

#[derive(Debug, Clone, Error, PartialEq, Eq)]
pub enum IpcError {
    #[error("ipc payload exceeds {MAX_IPC_BYTES} bytes")]
    TooLarge,
    #[error("invalid ipc json: {0}")]
    InvalidJson(String),
    #[error("unsupported protocol version {0}")]
    UnsupportedVersion(u8),
}

/// Request sent from chrome (`window.ipc.postMessage`) to core.
#[derive(Debug, Clone, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Request {
    pub v: u8,
    pub id: u64,
    #[serde(flatten)]
    pub cmd: Command,
}

/// One row of the Passwords page; the password itself is not included.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct PasswordItem {
    pub origin: String,
    pub site: String,
    pub username: String,
}

/// What a chrome-drawn window button does.
#[derive(Debug, Clone, Copy, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum WindowAction {
    Close,
    /// Yellow button; not available in native full screen.
    Minimize,
    /// Green button: enters or leaves native full screen.
    Zoom,
    /// Option-click on the green button: fills or restores the screen without full screen, as the system button does.
    Maximize,
}

#[derive(Debug, Clone, Deserialize, PartialEq)]
#[serde(tag = "cmd", content = "args", rename_all = "snake_case")]
pub enum Command {
    ChromeReady {
        fcp_ms: Option<f64>,
    },
    TabNew {
        url: Option<String>,
    },
    TabActivate {
        tab: TabId,
    },
    TabClose {
        tab: TabId,
    },
    TabReopen,
    TabPin {
        tab: TabId,
        pinned: bool,
    },
    TabMove {
        tab: TabId,
        pinned: bool,
        index: usize,
    },
    TabDuplicate {
        tab: TabId,
    },
    TabMuteToggle {
        tab: TabId,
    },
    TabCloseOthers {
        keep: TabId,
        /// Set once the user has agreed in the confirmation dialog.
        #[serde(default)]
        confirmed: bool,
    },
    TabCloseBelow {
        tab: TabId,
        #[serde(default)]
        confirmed: bool,
    },
    TabMoveToNewWindow {
        tab: TabId,
    },
    Navigate {
        input: String,
    },
    NavBack,
    NavForward,
    Reload,
    Stop,
    FindQuery {
        query: String,
        case_sensitive: bool,
    },
    FindNext,
    FindPrev,
    FindClear,
    FocusContent,
    SidebarToggle,
    SidebarSet {
        collapsed: bool,
    },
    SidebarPeek {
        peeking: bool,
    },
    /// Dragging the sidebar edge (U-14, U-20): 84 for icons, else 220 to 360. `save` is set when the drag ends.
    SidebarResize {
        width: u16,
        #[serde(default)]
        save: bool,
    },
    /// A tab menu or the profile popover opened in the icon sidebar (U-20): the chrome view needs the whole window
    /// for it while it is open.
    SidebarMenu {
        open: bool,
    },
    /// From the notice view: the height of its stack; zero removes the view.
    ToastLayout {
        height: u16,
    },
    /// Window buttons drawn by the chrome while native full screen hides the system ones (peek card).
    WindowControl {
        action: WindowAction,
    },
    PaletteOpen {
        mode: String,
    },
    PaletteQuery {
        query: String,
    },
    PaletteExecute {
        action: PaletteAction,
        new_tab: bool,
    },
    OverviewOpen,
    OverlayClose,
    AutocompleteQuery {
        prefix: String,
    },
    // M3: History (FR-HIS-01..04)
    HistoryQuery {
        query: String,
    },
    HistoryDelete {
        id: i64,
    },
    // M5: Archived tabs (FR-TAB-16)
    ArchivedTabsQuery {
        query: String,
    },
    ArchivedTabRestore {
        id: i64,
    },
    /// The browsing data page asks for sizes and sites (`DataOverview`).
    DataOverviewQuery,
    /// Remove what one site keeps, or what every site keeps.
    SiteDataRemove {
        site: Option<String>,
    },
    ClearData {
        range: String,
        history: bool,
        cache: bool,
        cookies: bool,
        #[serde(default)]
        passwords: bool,
    },
    // M3: Bookmarks (FR-BKM-01..03)
    BookmarkPopoverOpen,
    BookmarkSave {
        title: String,
        url: String,
        folder_id: Option<i64>,
        new_folder: Option<String>,
    },
    BookmarkRemove {
        id: Option<i64>,
        url: Option<String>,
    },
    BookmarksQuery {
        folder_id: Option<i64>,
        query: String,
    },
    /// Which browsers can be imported from; answered with `ImportSources`.
    ImportSourcesQuery,
    BookmarksImport {
        source: String,
        /// Also bring over recent history (FR-BKM-03); only when the user ticked it.
        #[serde(default)]
        history: bool,
        /// Move bookmarks that are already here into the folders the source has them in.
        #[serde(default)]
        restore: bool,
    },
    /// Bring chosen profiles of a browser into Lethe profiles of the same name.
    ImportProfiles {
        source: String,
        folders: Vec<String>,
        #[serde(default)]
        history: bool,
    },
    /// Delete the folders that hold no bookmark at any depth; asked for on the Bookmarks page.
    BookmarkFoldersRemoveEmpty,
    /// The whole bookmark tree for the sidebar; answered with `BookmarkTree`.
    BookmarkTreeQuery,
    /// Whether the sidebar section and which folders are open, remembered per profile.
    BookmarkTreeView {
        expanded: bool,
        open: Vec<i64>,
    },
    BookmarkOpen {
        id: i64,
        #[serde(default)]
        background: bool,
    },
    BookmarkRename {
        id: i64,
        title: String,
    },
    BookmarkMove {
        id: i64,
        folder_id: i64,
        before: Option<i64>,
    },
    BookmarkFolderNew {
        parent: Option<i64>,
        name: String,
    },
    BookmarkFolderRename {
        id: i64,
        name: String,
    },
    BookmarkFolderMove {
        id: i64,
        parent: Option<i64>,
        before: Option<i64>,
    },
    BookmarkFolderDelete {
        id: i64,
    },
    // M3: Downloads (FR-DL-01..04)
    DownloadsQuery,
    DownloadShowInFinder {
        id: i64,
    },
    DownloadOpen {
        id: i64,
        confirmed_executable: bool,
    },
    DownloadRetry {
        id: i64,
    },
    DownloadCancel {
        id: i64,
    },
    DownloadPause {
        id: i64,
    },
    DownloadResume {
        id: i64,
    },
    DownloadsClear,
    /// Write bookmarks (HTML) and settings into a folder the person picks.
    BackupExport,
    /// Restore bookmarks or settings from a file the person picks.
    BackupImport,
    ProfilesQuery,
    /// Create a profile. It does not switch to it.
    ProfileCreate {
        name: String,
        #[serde(default)]
        copy_bookmarks: bool,
        /// Chosen in the New profile dialog (U-24); left out, the profile gets a person in a free color.
        #[serde(default)]
        icon: Option<String>,
        #[serde(default)]
        color: Option<u8>,
    },
    /// Change a profile's icon (or letter) and color (U-24).
    ProfileAppearanceSet {
        id: String,
        icon: String,
        color: u8,
    },
    /// Make a profile the active one and restart so every window uses its data.
    ProfileSwitch {
        id: String,
    },
    /// Delete a profile and all of its data. `confirmed` must be true.
    ProfileDelete {
        id: String,
        #[serde(default)]
        confirmed: bool,
    },
    /// Open the native folder picker and store the result as the download folder (FR-SET-11).
    DownloadsChooseFolder,
    // M3: Site info, permissions, blocker, zoom (FR-SEC-01..04, FR-MENU-04)
    SiteInfoQuery,
    SitePermissionSet {
        origin: String,
        permission: String,
        decision: String,
    },
    SiteBlockerToggle {
        host: String,
        enabled: bool,
    },
    SiteZoomStep {
        delta_pct: i16,
    },
    SiteZoomReset,
    /// Settings > Sites (U-27): every site with a stored answer, zoom or blocker exception.
    SitesQuery,
    /// Forget a site's answers and zoom, and turn the blocker back on for its host.
    SiteReset {
        origin: String,
    },
    /// Back to 100% for a site, from Settings rather than its tab.
    SiteZoomClear {
        origin: String,
    },
    /// The blocker on or off for a host from Settings; open tabs of the host follow.
    SiteBlockerSet {
        host: String,
        enabled: bool,
    },
    PermissionPromptRespond {
        request_id: u64,
        decision: String,
    },
    // M3: Menus, share, settings, updates (FR-MENU-01..03, FR-SET-01..08)
    PagePrint,
    PageSave,
    PageViewSource,
    ShareAction {
        service: String,
    },
    CopyText {
        text: String,
    },
    SettingsQuery,
    SettingsUpdate {
        patch: serde_json::Value,
    },
    SearchEngineAdd {
        name: String,
        url_template: String,
    },
    SearchEngineSetDefault {
        keyword: String,
    },
    CheckForUpdates,
    /// Open the release page named by the update banner.
    UpdateBannerOpen,
    UpdateBannerDismiss,
    /// Ask for the third-party notices that ship with this build.
    LicensesQuery,
    SetDefaultBrowser,
    // M4: Private, split view, PiP, onboarding, tab discard
    PrivateWindowNew,
    SplitToggle,
    SplitFocusPane {
        pane: u8,
    },
    PipToggle,
    OnboardingFinish,
    TabDiscard {
        tab: TabId,
    },
    // FR-SEC-08 crash report left by the previous run
    CrashReportSend,
    CrashReportDiscard,
    // FR-TAB-15 task manager
    TaskStatsQuery,
    TaskSleep {
        tab: TabId,
    },
    TaskWakeAll,
    TabMemoryQuery {
        tab: TabId,
    },
    PasswordsQuery,
    /// Add (no original) or edit a saved login. `password` is absent when left unchanged.
    PasswordPut {
        #[serde(default)]
        original_origin: Option<String>,
        #[serde(default)]
        original_username: Option<String>,
        site: String,
        username: String,
        #[serde(default)]
        password: Option<Secret>,
    },
    PasswordDelete {
        origin: String,
        username: String,
    },
    /// Show, copy and fill ask the user to confirm who they are first.
    PasswordReveal {
        origin: String,
        username: String,
    },
    PasswordCopy {
        origin: String,
        username: String,
    },
    PasswordFill {
        username: String,
    },
    /// `save`, `never` or `not_now` for the login that was just submitted.
    PasswordSaveDecide {
        choice: String,
    },
    PasswordNeverRemove {
        origin: String,
    },
    /// Import passwords from a CSV export (U-25): pick the file and see what it holds, then save or
    /// drop. Reveal and trash act on the file that was imported last, never on a path from the page.
    PasswordsImportChoose,
    PasswordsImportConfirm,
    PasswordsImportCancel,
    PasswordsImportReveal,
    PasswordsImportTrash,
    OpenPanel {
        panel: String,
        /// Settings section to show (`profiles`, or `profiles_new` with the New profile form).
        #[serde(default)]
        section: Option<String>,
    },
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct TabView {
    pub id: TabId,
    pub title: String,
    pub url: String,
    pub favicon: Option<String>,
    pub loading: bool,
    pub pinned: bool,
    pub audio_playing: bool,
    pub muted: bool,
    pub unread: bool,
    pub discarded: bool,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ToastLevel {
    Success,
    Info,
    Warning,
    Error,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct ProfileView {
    pub id: String,
    pub name: String,
    pub is_active: bool,
    pub is_default: bool,
    /// An icon name, or `letter` for the first letter of the name (U-24).
    pub icon: String,
    /// Index of one of the eight profile colors; `None` for the color picked from the id.
    pub color: Option<u8>,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct ArchivedTabView {
    pub id: i64,
    pub url: String,
    pub title: String,
    pub archived_at: i64,
}

/// One site on the browsing data page and the kinds of data it keeps.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct SiteDataView {
    pub site: String,
    pub types: Vec<String>,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct HistoryItemView {
    pub id: i64,
    pub url: String,
    pub title: String,
    pub visited_at: i64,
    pub visit_count: i64,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct FolderView {
    pub id: i64,
    pub name: String,
    /// Bookmarks directly in this folder.
    pub count: i64,
    pub parent_id: Option<i64>,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct BookmarkView {
    pub id: i64,
    pub folder_id: Option<i64>,
    pub folder_name: String,
    pub title: String,
    pub url: String,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct DownloadView {
    pub id: i64,
    pub source_url: String,
    pub target_path: String,
    pub filename: String,
    pub total_bytes: Option<i64>,
    pub received_bytes: i64,
    pub state: String,
    pub error: Option<String>,
    pub is_executable: bool,
    /// Started in a private window; kept in memory only.
    pub private: bool,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct DownloadProgressView {
    pub id: i64,
    pub received_bytes: i64,
    pub total_bytes: Option<i64>,
}

/// The page's server certificate as Site info lists it (FR-SEC-01).
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct CertificateView {
    pub subject: String,
    pub issuer: String,
    pub valid_from_ms: i64,
    pub valid_until_ms: i64,
    /// Host names and addresses the certificate covers.
    pub names: usize,
    pub fingerprint: String,
}

/// A site in Settings > Sites (U-27).
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct SiteSettingsView {
    pub origin: String,
    pub host: String,
    /// Only answers that are not Ask.
    pub permissions: Vec<SitePermissionView>,
    pub zoom_pct: u16,
    /// The tracker and ad blocker is turned off for the host.
    pub blocker_off: bool,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct SitePermissionView {
    /// Where the choice is stored: the site's origin, or "<embedded>^<top>".
    pub origin: String,
    /// The embedded site's origin; `None` for the site in the address bar.
    pub site: Option<String>,
    pub permission: String,
    pub decision: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ImportSourceView {
    pub id: String,
    pub name: String,
    pub detail: String,
    /// macOS keeps Lethe out of this browser's files; only an exported file can be imported.
    pub blocked: bool,
    /// Filled when the browser has several profiles that can go into profiles of their own.
    pub profiles: Vec<ImportProfileView>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ImportProfileView {
    pub folder: String,
    /// The Lethe profile it goes into.
    pub name: String,
    pub bookmarks: usize,
    pub history: bool,
    /// That profile is there already.
    pub exists: bool,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct SearchEngineView {
    pub name: String,
    pub keyword: String,
    pub url_template: String,
    pub is_default: bool,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum SecurityState {
    Secure,
    Warning,
    Neutral,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct ErrorInfo {
    pub code: &'static str,
    pub message: String,
}

/// Event pushed from core to chrome (`window.lethe.onEvent(<json>)`).
/// One awake tab in the task manager. `memory_bytes` is `None` when it cannot be read.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct TaskRow {
    pub tab: TabId,
    pub title: String,
    pub memory_bytes: Option<u64>,
    pub cpu_pct: Option<u32>,
    /// The tab on screen; it cannot be put to sleep.
    pub active: bool,
    /// Covered by "Never sleep" or "Keep localhost awake".
    pub kept_awake: bool,
    /// Its process also serves another tab, so the numbers are for both.
    pub shared: bool,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Event {
    /// The Passwords page (FR-SEC-07). `locked`: secure storage refused to list.
    Passwords {
        items: Vec<PasswordItem>,
        never: Vec<String>,
        locked: bool,
    },
    /// Import from a CSV file (U-25). `stage`: `preview` (nothing saved yet), `done` or `failed`.
    PasswordImport {
        stage: String,
        file: String,
        /// Logins in the file that can be saved.
        count: usize,
        /// Of those, already saved with the same user name.
        existing: usize,
        /// Rows without a usable address or password.
        skipped: usize,
        added: usize,
        failed: usize,
        error: Option<String>,
        /// The file was moved to the Trash.
        trashed: bool,
    },
    PasswordSaveOffer {
        site: String,
        username: String,
        update: bool,
    },
    PasswordAccounts {
        site: String,
        accounts: Vec<String>,
    },
    /// Sent only after the identity prompt succeeded.
    PasswordRevealed {
        origin: String,
        username: String,
        password: Secret,
    },
    /// The previous run left a crash report; the user decides what happens to it (FR-SEC-08).
    CrashReport {
        text: String,
    },
    /// Task manager rows for this window's awake tabs (FR-TAB-15).
    TaskStats {
        rows: Vec<TaskRow>,
        total_tabs: usize,
        sleeping: usize,
    },
    TabMemory {
        tab: TabId,
        bytes: u64,
    },
    /// Outcome of `BookmarksImport` (FR-ONB-02). `error` is set when nothing or only part was saved.
    ImportResult {
        source: String,
        /// Bookmarks saved.
        imported: usize,
        /// Bookmarks that were here already.
        already: usize,
        /// Of those, how many were moved into the source's folders.
        moved: usize,
        /// History addresses added; `None` when history was not asked for.
        history: Option<usize>,
        error: Option<String>,
        /// The person closed the file dialog.
        cancelled: bool,
    },
    /// Answer to `ImportSourcesQuery`.
    ImportSources {
        sources: Vec<ImportSourceView>,
        /// The profile in use, and how many more profiles can be made.
        current: String,
        room: usize,
    },
    Response {
        id: u64,
        ok: bool,
        error: Option<ErrorInfo>,
    },
    TabsChanged {
        tabs: Vec<TabView>,
        active: Option<TabId>,
    },
    SidebarState {
        collapsed: bool,
        peeking: bool,
        width: u32,
        /// Auto-hide is "Never": the sidebar stays open, so the toggle button is hidden and the toggle commands do nothing.
        locked: bool,
    },
    /// Whether the address bar sits above the page (FR-NAV-09); the sidebar then hides its own.
    AddressBarPosition {
        top: bool,
    },
    /// The address of the Lethe page covering the tab (`lethe://history`), or none.
    InternalPage {
        address: Option<String>,
    },
    /// Rust took a page overlay down; the chrome hides it without answering.
    ClosePanels,
    WindowFullscreen {
        active: bool,
    },
    /// Whether the window is the key window; the chrome greys its window buttons when it is not.
    WindowFocus {
        active: bool,
    },
    NavState {
        tab: TabId,
        url: String,
        title: String,
        loading: bool,
        can_back: bool,
        can_forward: bool,
        security: SecurityState,
    },
    FocusAddressBar,
    OpenFindBar,
    FindResult {
        tab: TabId,
        query: String,
        active_match: usize,
        total_matches: usize,
    },
    OpenPalette {
        mode: String,
    },
    PaletteResults {
        query: String,
        groups: Vec<PaletteGroup>,
    },
    OpenOverview,
    CloseOverlays,
    AutocompleteSuggestion {
        suggestion: Option<AutocompleteMatch>,
    },
    /// Cache and site data of the active profile, measured on disk.
    DataOverview {
        cache_bytes: u64,
        site_bytes: u64,
        sites: Vec<SiteDataView>,
    },
    HistoryList {
        entries: Vec<HistoryItemView>,
    },
    SitesList {
        sites: Vec<SiteSettingsView>,
    },
    /// `supported` is false when this macOS cannot keep separate website data per profile.
    Profiles {
        profiles: Vec<ProfileView>,
        supported: bool,
    },
    /// `total` counts the whole archive, `items` only what matches the query.
    ArchivedTabs {
        items: Vec<ArchivedTabView>,
        total: i64,
        query: String,
    },
    BookmarkStatus {
        url: String,
        bookmarked: bool,
        bookmark: Option<BookmarkView>,
        folders: Vec<FolderView>,
        /// Folder a new bookmark was saved in last, offered again.
        last_folder: Option<i64>,
    },
    BookmarkTree {
        /// The folder whose contents are shown at the top level.
        root: i64,
        folders: Vec<FolderView>,
        bookmarks: Vec<BookmarkView>,
        expanded: bool,
        open: Vec<i64>,
    },
    BookmarksData {
        folders: Vec<FolderView>,
        bookmarks: Vec<BookmarkView>,
    },
    DownloadsList {
        items: Vec<DownloadView>,
    },
    DownloadProgress {
        items: Vec<DownloadProgressView>,
    },
    /// The newer release to announce; `None` hides the banner.
    UpdateBanner {
        version: Option<String>,
    },
    /// The text of `THIRD_PARTY_LICENSES.txt`.
    Licenses {
        text: String,
    },
    SiteInfo {
        origin: String,
        host: String,
        security: SecurityState,
        cert_summary: String,
        certificate: Option<CertificateView>,
        cookie_count: usize,
        zoom_pct: u16,
        /// Settings > Sites default zoom: what "reset" goes back to (U-27).
        default_zoom_pct: u16,
        blocker_enabled: bool,
        blocker_exempt: bool,
        permissions: Vec<SitePermissionView>,
    },
    OpenPanel {
        panel: String,
        section: Option<String>,
    },
    /// Closing this many tabs needs a yes first; `action` is `others` or `below`.
    CloseTabsConfirm {
        action: String,
        tab: TabId,
        count: usize,
    },
    PermissionPrompt {
        request_id: u64,
        origin: String,
        embedded_in: Option<String>,
        permissions: Vec<String>,
    },
    /// The page that asked is gone; close its dialog.
    PermissionPromptCancel {
        request_id: u64,
    },
    Toast {
        level: ToastLevel,
        message: String,
        detail: Option<String>,
    },
    ShareQrCode {
        url: String,
        title: String,
        size: u16,
        path_d: String,
    },
    SettingsState {
        settings: serde_json::Value,
        search_engines: Vec<SearchEngineView>,
        blocker_exceptions: Vec<String>,
        is_default_browser: bool,
        read_only_schema: Option<u32>,
        app_version: String,
        blocked_count: u64,
    },
    PrivateMode {
        private: bool,
    },
    SplitState {
        active: bool,
        ratio_pct: u16,
        focused_pane: u8,
        secondary_url: Option<String>,
        secondary_title: Option<String>,
    },
    ExecutableDownloadPrompt {
        id: i64,
        filename: String,
        path: String,
    },
    PageSource {
        url: String,
        source: String,
    },
}

/// Parse and validate a chrome IPC message body.
pub fn parse_request(body: &str) -> Result<Request, IpcError> {
    if body.len() > MAX_IPC_BYTES {
        return Err(IpcError::TooLarge);
    }
    let req: Request = match serde_json::from_str(body) {
        Ok(req) => req,
        Err(first) => retry_without_empty_args(body)
            .ok_or_else(|| IpcError::InvalidJson(first.to_string()))?,
    };
    if req.v != PROTOCOL_VERSION {
        return Err(IpcError::UnsupportedVersion(req.v));
    }
    Ok(req)
}

/// Commands without parameters are unit variants, which refuse `"args":{}`. The chrome sends an
/// empty object for them, so retry once with `args` removed. Any other failure stays an error.
fn retry_without_empty_args(body: &str) -> Option<Request> {
    let mut value: serde_json::Value = serde_json::from_str(body).ok()?;
    let object = value.as_object_mut()?;
    if !object
        .get("args")
        .and_then(serde_json::Value::as_object)
        .is_some_and(serde_json::Map::is_empty)
    {
        return None;
    }
    object.remove("args");
    serde_json::from_value(value).ok()
}

/// Encode an event as a safe JS call using `serde_json` literal serialization.
pub fn encode_event_js(event: &Event) -> Result<String, IpcError> {
    let json = serde_json::to_string(event).map_err(|e| IpcError::InvalidJson(e.to_string()))?;
    Ok(format!("window.lethe && window.lethe.onEvent({json});"))
}

/// Address shown for the panels that fill the page area under the toolbar (FR-NAV-09).
pub fn internal_page_address(panel: &str) -> Option<&'static str> {
    match panel {
        "history" => Some("lethe://history"),
        "clear_data" => Some("lethe://data"),
        "bookmarks" => Some("lethe://bookmarks"),
        "archived_tabs" => Some("lethe://archived"),
        "task_manager" => Some("lethe://tasks"),
        "passwords" => Some("lethe://passwords"),
        _ => None,
    }
}

/// The panel a typed Lethe address stands for, the reverse of [`internal_page_address`].
pub fn internal_page_panel(input: &str) -> Option<&'static str> {
    let typed = input.trim().trim_end_matches('/');
    [
        "history",
        "clear_data",
        "bookmarks",
        "archived_tabs",
        "task_manager",
        "passwords",
    ]
    .into_iter()
    .find(|panel| internal_page_address(panel).is_some_and(|a| a.eq_ignore_ascii_case(typed)))
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;

    #[test]
    fn window_control_parses_close_and_zoom() {
        let req =
            parse_request(r#"{"v":1,"id":7,"cmd":"window_control","args":{"action":"close"}}"#)
                .unwrap();
        assert_eq!(
            req.cmd,
            Command::WindowControl {
                action: WindowAction::Close
            }
        );
        let req =
            parse_request(r#"{"v":1,"id":8,"cmd":"window_control","args":{"action":"zoom"}}"#)
                .unwrap();
        assert_eq!(
            req.cmd,
            Command::WindowControl {
                action: WindowAction::Zoom
            }
        );
        let req =
            parse_request(r#"{"v":1,"id":10,"cmd":"window_control","args":{"action":"maximize"}}"#)
                .unwrap();
        assert_eq!(
            req.cmd,
            Command::WindowControl {
                action: WindowAction::Maximize
            }
        );
        assert!(
            parse_request(r#"{"v":1,"id":9,"cmd":"window_control","args":{"action":"x"}}"#)
                .is_err()
        );
    }

    #[test]
    fn unit_commands_accept_an_empty_args_object() {
        let req = parse_request(r#"{"v":1,"id":3,"cmd":"profiles_query","args":{}}"#).unwrap();
        assert_eq!(req.cmd, Command::ProfilesQuery);
        let req = parse_request(r#"{"v":1,"id":4,"cmd":"settings_query"}"#).unwrap();
        assert_eq!(req.cmd, Command::SettingsQuery);
        // A non-empty object for a unit command and a missing required field stay errors.
        assert!(parse_request(r#"{"v":1,"id":5,"cmd":"profiles_query","args":{"x":1}}"#).is_err());
        assert!(parse_request(r#"{"v":1,"id":6,"cmd":"profile_switch","args":{}}"#).is_err());
    }

    #[test]
    fn parses_valid_requests_and_rejects_bad_ones() {
        let req =
            parse_request(r#"{"v":1,"id":7,"cmd":"navigate","args":{"input":"example.com"}}"#)
                .unwrap();
        assert_eq!(req.id, 7);
        assert_eq!(
            req.cmd,
            Command::Navigate {
                input: "example.com".into()
            }
        );

        assert_eq!(
            parse_request(r#"{"v":2,"id":1,"cmd":"reload"}"#),
            Err(IpcError::UnsupportedVersion(2))
        );
        assert!(matches!(
            parse_request(r#"{"v":1,"id":1,"cmd":"reload","extra":1}"#),
            Err(IpcError::InvalidJson(_))
        ));
        assert_eq!(
            parse_request(
                r#"{"v":1,"id":3,"cmd":"sidebar_resize","args":{"width":84,"save":true}}"#
            )
            .unwrap()
            .cmd,
            Command::SidebarResize {
                width: 84,
                save: true
            }
        );
        assert_eq!(
            parse_request(r#"{"v":1,"id":4,"cmd":"sidebar_resize","args":{"width":300}}"#)
                .unwrap()
                .cmd,
            Command::SidebarResize {
                width: 300,
                save: false
            }
        );
        assert_eq!(
            parse_request(
                r#"{"v":1,"id":5,"cmd":"site_reset","args":{"origin":"https://a.example"}}"#
            )
            .unwrap()
            .cmd,
            Command::SiteReset {
                origin: "https://a.example".into()
            }
        );
        assert_eq!(
            parse_request(r#"{"v":1,"id":6,"cmd":"sites_query"}"#)
                .unwrap()
                .cmd,
            Command::SitesQuery
        );
        let big = "a".repeat(MAX_IPC_BYTES + 1);
        assert_eq!(parse_request(&big), Err(IpcError::TooLarge));
    }

    #[test]
    fn encodes_event_with_escaped_json_literal() {
        let js = encode_event_js(&Event::NavState {
            tab: TabId(1),
            url: "https://example.com/".into(),
            title: "Hello \"</script>".into(),
            loading: false,
            can_back: true,
            can_forward: false,
            security: SecurityState::Secure,
        })
        .unwrap();
        assert!(js.starts_with("window.lethe && window.lethe.onEvent("));
        assert!(js.ends_with(");"));
        assert!(js.contains(r#"\"</script>"#));
    }

    #[test]
    fn parses_pinned_and_move_commands() {
        let pin = parse_request(r#"{"v":1,"id":2,"cmd":"tab_pin","args":{"tab":3,"pinned":true}}"#)
            .unwrap();
        assert_eq!(
            pin.cmd,
            Command::TabPin {
                tab: TabId(3),
                pinned: true
            }
        );

        let mv = parse_request(
            r#"{"v":1,"id":3,"cmd":"tab_move","args":{"tab":3,"pinned":false,"index":1}}"#,
        )
        .unwrap();
        assert_eq!(
            mv.cmd,
            Command::TabMove {
                tab: TabId(3),
                pinned: false,
                index: 1
            }
        );

        let dup =
            parse_request(r#"{"v":1,"id":4,"cmd":"tab_duplicate","args":{"tab":1}}"#).unwrap();
        assert_eq!(dup.cmd, Command::TabDuplicate { tab: TabId(1) });
    }

    #[test]
    fn only_page_area_panels_have_an_address() {
        assert_eq!(internal_page_address("history"), Some("lethe://history"));
        assert_eq!(
            internal_page_address("passwords"),
            Some("lethe://passwords")
        );
        assert_eq!(internal_page_address("clear_data"), Some("lethe://data"));
        assert_eq!(internal_page_address("settings"), None);
        assert_eq!(internal_page_address("downloads"), None);
    }

    #[test]
    fn typed_lethe_addresses_name_their_panel() {
        assert_eq!(
            internal_page_panel(" lethe://tasks/ "),
            Some("task_manager")
        );
        assert_eq!(internal_page_panel("Lethe://Data"), Some("clear_data"));
        for other in ["lethe://settings", "lethe://history.example", "history"] {
            assert_eq!(internal_page_panel(other), None, "{other}");
        }
    }
}
