# Lethe Browser: Technical Requirements and Architecture Decisions (TRD)

> **Naming:** the product is **Lethe**: `lethe-*` crates, `lethe://`, `Lethe.app` and `LETHE_*`. The profile lives in `Lethe/` (database `lethe.db`); support for profiles, schemes and variables of the former name was removed on 2026-12-09. The bundle identifier is `app.lethebrowser.Lethe`. The Figma variable collection keeps its original name.

Version: 1.0.0 | Date: 2026-12-09 | Owner: Kay | Status: Draft for approval
Source of truth for requirements: `02-PRD.md` (v1.0.0). Every FR/NFR ID cited here exists in that file. Research below is dated 2026-12-03 and was not repeated for this update.
Research date: 2026-12-03. Versions quoted from crates.io, docs.rs, lib.rs, Apple docs and project changelogs found via web search/extract on this date.

Legend
- [V] verified in a source read during this research (URL in Appendix A).
- [U] unverified: not confirmed; must be checked in the named spike before it is relied on.
- [I] inference from verified facts.
- [P] confirmed by the Stage 0 probe run on 2026-12-10 (§9.2, `spikes/stage0-webkit-probe/`), macOS 26.7.1 on Apple Silicon.

---

## 1 Context and goals

### 1.1 Scope
- Architecture covers MVP milestones M0 to M4 (PRD §5). Post-MVP items FR-SEC-07, FR-BKM-03 import and FR-TAB-12 discard were built on 2026-12-10. FR-ADV-02 (AI panel) dropped 2026-12-03: no AI features, no provider client.
- Platform: macOS 14+ on Apple Silicon (A3, confirmed by Kay 2026-12-03). Universal binary is P2 (NFR-PLAT-01).
- Team: one developer (R4). Architecture favors few dependencies and few moving parts.
- Dev machine: Apple Silicon, macOS 26.7.1, Homebrew present, Rust toolchain not installed (A4, blocker for M0).

### 1.2 Technical goals derived from PRD

| Goal | Source | Architectural implication |
|---|---|---|
| Cold start <= 1.0 s, warm <= 0.5 s | NFR-PERF-01 | Lazy-create content WebViews; chrome WebView first; no blocking I/O before first paint |
| Tab switch / palette open <= 100 ms; 60 fps sidebar | NFR-PERF-02 | Sidebar animations are CSS transform only; IPC round-trip budget 5 ms |
| Shell idle RAM <= 250 MB with 1 tab (excl. page content) | NFR-PERF-03 | Measure chrome WebView + WebKit helper share; see §10 |
| No unsafe without SAFETY note; cargo audit clean | NFR-SEC-01 | `unsafe` confined to one platform crate (§7.2) |
| No usage telemetry; update check and crash reports opt-in | NFR-SEC-02 | No analytics crate; updater and crash reporting off by default |
| Full keyboard, VoiceOver labels, WCAG 2.2 AA | NFR-A11Y-01 | Chrome in HTML: ARIA roles, focus order, system colors checked by contrast tooling |
| Dark only, Cora variables, SF Pro Rounded, Lucide | NFR-UX-01 | Design tokens exported to one CSS file; no light-mode code path |
| Session restore after force-quit; atomic writes | NFR-REL-01, FR-TAB-10, FR-SET-08 | SQLite WAL for data; temp-file + rename for settings (ADR-003) |
| Signed + notarized .app/.dmg | NFR-DIST-01 | Hardened runtime; Developer ID; no Mac App Store (§7.4) |

### 1.3 Non-goals (architecture)
- No extension host, no sync server, no accounts. Windows/Linux are planned after 1.0.0: no abstraction layer or `cfg` shims yet; keep platform code in `lethe-platform-macos`.

---

## 2 Decision records

### ADR-001 Browser engine

Status: Confirmed by Kay for M1+ (Wry + WKWebView). M0 spikes completed with accepted fallbacks/deferrals recorded in §9.1.
Decision: Wry (tauri-apps) on WKWebView for MVP. CEF and Servo rejected for MVP.

| Criterion | Wry + WKWebView | CEF (`cef` crate) | Servo (embedding) |
|---|---|---|---|
| Latest version | wry 0.57.3 [V]. Minor releases in 2026: 0.55.0 (Mar 23), 0.56.0 (Jul 30), 0.57.1 (Oct 23), 0.57.3 (Nov) [V lib.rs]. Pre-1.0: expect breaking minors [I] | `cef` 156.7.0+156.0.31, Nov 19 2026 [V lib.rs] | servo 0.1.0 on crates.io, Apr 13 2026 [V servo.org] |
| Effort to MVP | Low. Native window + WebView in a few hundred lines [I] | High. C++ wrapper build, helper app bundling, 5 helper apps, custom process model [V Tauri CEF docs] | High. Embedding API exists [V docs.rs/Servo]; daily-driver feature set (downloads, PiP, print, find) unverified [U] |
| Feature coverage vs PRD | Gaps listed in 2.1.1; most P0 items reachable via public API or objc2 | Full Chromium: most features available; some need CEF API work | Unverified [U]; not assessed deeper because of maturity |
| Security updates | Shipped with macOS (WebKit patched by OS updates) [I] | Lethe must ship Chromium updates itself; cadence burden [I] | Pre-1.0; no security process evidence reviewed [U] |
| Binary / install size | Small app binary; uses OS WebKit [I] | ~1 GB binary distribution download per platform at build time [V Tauri docs]; third-party wrymium reports a 257 MB bundle for a CEF app [V, third-party, not reproduced] | Unverified [U] |
| Maintenance | Tauri org, active 2026 releases [V] | tauri-apps/cef-rs and CEF upstream, active [V] | Servo project, active [V] |
| Extension support | None (WKWebView) [I] | Partial/limited depending on runtime [U] | None expected [I] |
| Process/memory | WebKit WebContent + Networking processes; multiple views share processes [U] | Chromium multi-process; higher baseline [I] | Unverified [U] |
| Known blockers | Missing public APIs (2.1.1) | Allocator shim aborts host on single allocation > ~2 GiB on macOS (CEF issue #4260, CEF 150, macOS 26.2) [V]; this affects any Rust `Vec` growth in the Lethe process | Maturity |

Consequences of choosing Wry + WKWebView:
- Engine updates arrive with macOS; Lethe does not carry a Chromium update treadmill [I].
- Parity gaps must be handled by workarounds or deferred (2.1.1).
- Engine swap later is possible only behind a `WebViewHost` trait in `lethe-core` if the boundary is kept thin. Do not build the trait now (YAGNI); keep wry calls inside `lethe-platform-macos`.

#### 2.1 Research contradicts the recommendation?
No. Evidence supports Wry + WKWebView for MVP. Three findings to watch:
- Wry's `build_as_child` works on macOS [V docs.rs], so multi-WebView layout is possible; multi-tab use of many child WebViews is not explicitly documented [U, S2].
- WKWebView gaps are real and shape the plan (2.1.1).
- tao and wry move fast; pin exact versions in `Cargo.lock` and review changelogs before each bump.

#### 2.1.1 WKWebView gaps and handling

| Need | API status | Handling |
|---|---|---|
| Download start, progress, completion | wry's handler only picks the target path; `download_native.rs` is the `WKDownload` delegate (macOS 11.3+) and reads `NSProgress` | Built 2026-12-10 (FR-DL-01, FR-DL-02) |
| Download pause / resume | Public: `cancel:` returns resume data; `resumeDownloadFromResumeData:` | Built 2026-12-10: Pause = cancel keeping the partial file; resume data saved under the profile's `resume/` folder; without resume data the download restarts |
| Find in page | `findString:withConfiguration:completionHandler:` macOS 11.0+ [V]; `WKFindResult` exposes `matchFound` [V API diff]; match count not in API [I] | Use WebKit find for navigation; compute "n of m" with injected JS (TreeWalker) (FR-FIND-01) |
| Find case sensitivity | `WKFindConfiguration.caseSensitive` [V] | Direct |
| Print | `printOperationWithPrintInfo:` / `printOperation(with:)` macOS 11.0+ [V] | Direct (FR-MENU-01) |
| Zoom per site | `WKWebView.pageZoom` macOS 11.0+ [V] | Direct (FR-MENU-04) |
| Content blocking | `WKContentRuleListStore` + `WKUserContentController.add(_:)`; macOS 10.13+ [V Apple]; `if-frame-url` supported [V WWDC22] | Compile bundled JSON rule list (FR-SEC-04) |
| Private window data | `WKWebsiteDataStore.nonPersistent()` [V] | Direct (FR-SEC-06) |
| Clear browsing data | `WKWebsiteDataStore` data-removal API [U exact call; class verified] | Verify in S6 / M3 |
| Browsing data page | Sites from `fetchDataRecordsOfTypes`, one site removed with `removeDataOfTypes:forDataRecords:`; the two totals are measured from the profile's WebKit folders off the main thread (`web_data.rs`) | Live check `privacy_verify` |
| Favicon | No public API [I] | Injected JS reads `link[rel~=icon]` (fallback `/favicon.ico`) and returns only the address. `favicon.rs` downloads it with an ephemeral `NSURLSession` (no cookies, Safari user agent, 15 s, at most 1 MB), redraws it as a 32 px PNG `data:` URL and the session keeps it (`session_icons`, `user_version` 4); FR-NAV-06 |
| Page background | `WKWebView` has no public switch [I] | `drawsBackground` (key-value coding) is set after each commit, so a page with no background of its own is white in dark mode instead of showing the window colour (`layout_verify`) |
| Tab audio playing / mute | No public API. Private `_isPlayingAudio` and `_setPageMuted:` | Built 2026-12-10 (FR-TAB-04, FR-TAB-05): used only after `respondsToSelector:`; without them, page scripts report sound and mute media as it starts (logged once). Using private selectors rules out the Mac App Store; the owner can switch to scripts only |
| Current page certificate chain | `-[WKWebView serverTrust]` (public) | Leaf certificate read with `SecTrustCopyCertificateChain`; names and dates parsed from DER in `lethe-core::x509`, SHA-256 by CommonCrypto; FR-SEC-01 |
| Picture-in-picture for video | HTML `requestPictureInPicture` / `webkitSetPresentationMode` exist in WebKit [V Apple, Safari docs]; availability in WKWebView on macOS [U] | Test in S2/M4; FR-ADV-03 yellow |
| Tab discard | No API [I] | Tear down WKWebView, keep URL + interaction state; FR-TAB-12 triggered by `kern.memorystatus_vm_pressure_level`, polled every 30 s |
| Web notifications | Not confirmed [U] | Treat FR-SEC-02 notifications as unsupported until verified |
| Translation engine | None in WebKit public API [I] | Out of scope; no translate setting (01 OD-06) |
| Extensions | None [I] | Out of scope (PRD §9) |

### ADR-002 Chrome UI rendering

Options:

| Criterion | A. HTML/CSS in dedicated chrome WKWebView | B. Native AppKit via objc2 | C. Rust GUI toolkit (egui, iced, slint, etc.) |
|---|---|---|---|
| Matches Figma tokens (Cora variables, radius, spacing) | Direct: CSS custom properties from tokens [I] | Manual mapping to NSColor/NSView [I] | Custom theme; SF Pro Rounded text rendering uncertain [I] |
| SF Pro Rounded + Lucide 1.5 stroke | Lucide as inline SVG; SF Pro Rounded via CSS `font-family: ui-rounded, system-ui` (WebKit generic; verify in spike S3) [U] | SF Pro Rounded native via `NSFontDescriptor` rounded design; Lucide as images/paths [I] | Lucide via SVG only if toolkit supports it [U] |
| 60 fps sidebar animation | CSS transforms on compositor; validate in S3 [U] | Core Animation, strong [I] | Depends on toolkit [U] |
| Overlay over content (palette, popovers) | Chrome view above content view; expand bounds while overlay open (2.2.1) | NSPopover / sheets native [I] | Second window or custom layers [I] |
| Accessibility (VoiceOver) | ARIA on web content; WKWebView exposes it to AX [I] | Native AX, strongest [I] | Toolkit-dependent, often weak [I] |
| Unsafe code (NFR-SEC-01) | None in UI layer | Heavy objc2 use; many calls are `unsafe fn` [V objc2-web-kit docs]; adds unsafe surface | Usually none, but toolkit-internal |
| Iteration speed for a solo dev | Fast: hot reload of HTML/CSS/JS from disk in debug [I] | Slow: each view is Swift-like code in Rust | Medium |
| Extra memory | One extra WebKit WebContent process for chrome [I] | Lowest | Low to medium |
| Engine coupling | Uses the same IPC channel as content | None | None |

Decision: Confirmed A (HTML/CSS in a dedicated chrome WKWebView) for M1+. Keep one chrome WebView per window and lazy-create content WebViews; do not instantiate all restored tabs at startup. Verify §10 budgets before claiming a lightweight browser. Report cold-baseline RSS and warmed-cycle RSS separately.
Reasons:
- Fastest path to the Figma design; design tokens convert to CSS variables directly (NFR-UX-01).
- Command palette, find bar, popovers, and settings pages are web-like UI; one renderer covers them.
- Keeps `unsafe` out of the UI layer (NFR-SEC-01).
- Risk: memory of the extra WebKit process and overlay hit-testing. Both are validated by spike S3 and measured in §10.

Fallback: if S3 fails on latency or overlay hit-testing, build the sidebar natively (B) and keep HTML for palette and settings.

#### 2.2.1 Layout model
- Window content view contains two child WKWebViews:
  - Content WebView: right of sidebar (or full width when collapsed), inset 8 px, radius 12 (PRD §8). Only the active tab's view is attached; others are hidden or detached (S2).
  - Chrome WebView: sidebar region (260 px) by default. When an overlay (FR-CMD-01, FR-FIND-01, popovers) is open, its bounds expand to cover the window, with the scrim drawn in HTML. Clicks on transparent parts of a WKWebView are not passed through, so bounds must be resized rather than relying on transparency. Validated in S3.
- Chrome WebView sits above content WebView in z-order.

### ADR-003 Persistence

Decision:
- SQLite via `rusqlite` 0.43.0 with `bundled` feature (bundles SQLite 3.54.1) [V crates.io, rusqlite 0.43.0 Nov 15 2026]. Used for history, bookmarks, downloads, permissions, zoom, session, favorites, search engines.
- Settings: TOML file (`settings.toml`), with `schema_version` integer, validated on load (FR-SET-08). TOML chosen over JSON for hand-editable config; crate `toml` version [U].
- Paths: `~/Library/Application Support/Lethe/`. The profile holds `lethe.db`, `settings.toml` and `ui_prefs.json`. `LETHE_DATA_DIR` / `LETHE_STATE_DIR` override the path. Default downloads: `~/Downloads` (FR-DL-01).

Rules:
- SQLite: `PRAGMA journal_mode=WAL; PRAGMA synchronous=FULL; PRAGMA foreign_keys=ON;` Single writer thread owns the write connection (ADR-004). Schema migrations in numbered SQL strings; `PRAGMA user_version` tracks version.
- Atomic writes for files (settings, exports): write to `settings.toml.tmp` in the same directory, `sync_all()`, `rename()` over target, then fsync the directory. Stdlib only.
- Session: saved on tab/navigation change, debounced 500 ms, in one transaction that replaces the session rows (NFR-REL-01).
- Private window: no writes to any table; in-memory state only (FR-SEC-06).
- Closed-tab stack (FR-TAB-01 reopen): in-memory, capped at 25 entries, also persisted in session so it survives crash [I].

Rejected: Core Data (heavy, Apple-specific, weak Rust story), sled/redb (no SQL, extra format to maintain), JSON for history (no indexes, rewrites on change).

### ADR-004 Process and threading model

Decision:
- Single Lethe process. WebKit spawns its own WebContent and Networking processes; Lethe does not manage them directly.
- Main thread: tao event loop, all WKWebView/AppKit objects, all `MainThreadMarker` work, the entire tab manager and permissions manager state. No locks needed for UI state.
- Store thread: one `std::thread` owns the rusqlite write connection; receives commands via `std::sync::mpsc`; posts results back via tao `EventLoopProxy::send_event` [V tao changelog mentions `EventLoopProxy::send_event`].
- Async runtime: none for MVP. Use blocking std I/O on the store thread and a download worker only if needed. Add `tokio` only if the update check (FR-SET-07) or another dependency requires it [I]. Tokio is not added speculatively.
- Logging: `tracing` 0.1.44 [V crates.io] with `tracing-subscriber` writing to `~/Library/Logs/Lethe/`. No network export (NFR-SEC-02).

Threading rules:
- Every WebKit or AppKit call happens on the main thread.
- Background threads send only plain data (`Send`) to the main thread.
- Store calls are fire-and-forget for writes; reads needed for UI (palette, history page) are request/response with a correlation ID.

#### 2.4.1 Chrome <-> core IPC

Transport:
- Chrome to core: `window.ipc.postMessage(String)` handled by wry `with_ipc_handler`. S3 observed the callback on the main thread on macOS 26.7.1 with wry 0.58.2.
- Core to chrome: `WebView::evaluate_script(js)`; payload is `serde_json::to_string(&event)` embedded as a JSON literal. Never build JS by string concatenation of user data.
- Only the chrome WebView gets the IPC handler. S3 found `window.ipc` and `window.webkit.messageHandlers.ipc` undefined in its content WebView without a handler. Its URI guard accepted `cora://chrome/index.html` and rejected the loopback HTTP fixture; this is not a general proof of sender isolation.

Schema (sketch, Rust serde types in `lethe-core::ipc`):

```rust
// Chrome -> core. Max body 64 KiB; larger is rejected.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Request {
    v: u8,                     // protocol version, must be 1
    id: u64,                   // correlation id chosen by chrome
    #[serde(flatten)]
    cmd: Command,
}

#[derive(Deserialize)]
#[serde(tag = "cmd", content = "args", rename_all = "snake_case")]
enum Command {
    TabNew { url: Option<String> },
    TabActivate { tab: TabId },
    TabClose { tab: TabId },
    TabPin { tab: TabId, pinned: bool },
    TabMove { tab: TabId, index: u32, pinned: bool },
    Navigate { input: String },            // address bar text; core decides URL vs search (FR-NAV-01)
    NavBack, NavForward, Reload, Stop,
    SidebarSet { collapsed: bool },
    PaletteQuery { query: String },        // FR-CMD-02
    FindStart { query: String, case_sensitive: bool },
    FindStep { forward: bool },
    HistoryList { query: Option<String>, limit: u32 },
    BookmarkAdd { url: String, title: String, folder: Option<i64> },
    // Sidebar tree (FR-BKM-04): BookmarkTreeQuery, BookmarkTreeView, BookmarkOpen, BookmarkRename,
    // BookmarkMove, BookmarkFolderNew / Rename / Move / Delete, BookmarkFoldersRemoveEmpty
    // Import by profile (FR-BKM-05): ImportProfiles { source, folders, history }. Names come from
    // the browser's `Local State`; each Lethe profile's database is opened, added to and closed
    SettingsGet { key: String },
    SettingsSet { key: String, value: serde_json::Value },
    DownloadAction { id: i64, action: DownloadOp }, // pause, resume, cancel, retry, show, clear
    PermissionPromptRespond { request_id: u64, decision: String }, // allow, block, ask
}

// Core -> chrome (evaluate_script): window.lethe.onEvent(<json>)
#[derive(Serialize)]
#[serde(tag = "type", rename_all = "snake_case")]
enum Event {
    Response { id: u64, ok: bool, data: Option<serde_json::Value>, error: Option<ErrorInfo> },
    TabsChanged { tabs: Vec<TabView>, active: TabId },
    NavState { tab: TabId, url: String, title: String, loading: bool, can_back: bool, can_forward: bool },
    DownloadProgress { id: i64, received: u64, total: Option<u64> },
    Toast { level: ToastLevel, message: String, detail: Option<String> },   // drawn by the notice view
}
```

Validation:
- `v != 1` or unknown fields: reject with `ok: false, error.code = "bad_request"`.
- `TabId` is an integer newtype, never a string path.
- URL inputs parsed with the `url` crate [U version] before use; see §5.3.

---

### ADR-005 Tab lifecycle: sleep, archive, task manager

Status: Implemented for FR-TAB-13, FR-TAB-14, FR-TAB-16 and FR-SET-10 (2026-12-09, T-202, T-203, T-301, T-307); task manager not built. Kay has not signed off the ADR itself.

States: active, then sleeping (WebView discarded), then archived (removed from sidebar, row kept).

| Item | Approach | Open or unverified |
|---|---|---|
| Sleep (FR-TAB-13) | Reuse FR-TAB-12: `TabManager::set_discarded` with `capture_interaction_state` / `restore_interaction_state`; add last-active timestamp and timer | Built: `lethe_core::sleep::SleepTracker` keeps a last-active clock per tab (restarted when a tab is left or used), a scan every 15 s finds tabs idle past the delay (or idle 5 minutes beyond the four most recently used background tabs, `AWAKE_CAP`/`CAP_IDLE`), and `SLEEP_CHECK_JS` runs in the page before discarding. Edited fields (value differs from its default, checkbox/option state, chosen files, non-empty `contenteditable`, `designMode`) block sleep; same-origin frames are scanned to depth 3. Back/forward list and scroll come back through `capture_interaction_state` and `open_tab_with_options` (`sleep_verify`). Limits: a field that script pre-filled counts as edited, so that tab stays awake (safe side); cross-origin frames are not scanned; a blocked tab is asked again after 2 minutes. In the sidebar a sleeping tab has a dimmed icon and "asleep" in its label and tooltip |
| Exceptions (FR-TAB-14) | Match host against `never_sleep`; treat `localhost`, `127.0.0.1`, `[::1]`, `*.localhost` as local | Built: `SleepPolicy::exempt` (hosts are lowercase, an entry covers its subdomains, `*.host` is accepted as `host`; `localhost`, `*.localhost`, `127.0.0.0/8` and `::1` are local). Media: the tab's `audio_playing` flag plus a page scan for `<audio>`/`<video>` that is playing, not muted and with volume; a camera or microphone capture state from WebKit counts as a call. Web Audio and audio in other-site frames are not seen by the page scan but are by WebKit's own playing flag (`_isPlayingAudio`, private), which feeds `audio_playing` (`audio_verify`). Playing media was confirmed live on a generated tone (`sleep_verify`); a real call (camera or microphone) was not tested |
| Task manager (FR-TAB-15) | Sample footprint and CPU time per WebContent process | Feasible (T-006, §9.2): each tab's WKWebView had its own WebContent process; its pid comes from the private `_webProcessIdentifier` property and `proc_pid_rusage` reads footprint and CPU time without extra permissions [P]. Private property, so behind a fallback (show the total only) |
| Archive (FR-TAB-16) | Move tabs unused for 7 days to `archived_tabs`; pinned tabs excluded | Whether to keep interaction state |
| Profiles (FR-SET-10) | One `WKWebsiteDataStore` and one SQLite file per profile | Identifier-based data store on macOS 14 and Keychain separation [U] |

Tab sleep is the main lever for NFR-PERF-04; measure before claiming Lethe is light.

### ADR-006 Open source and platforms

Status: Direction decided by Kay (2026-12-08); license MPL-2.0 (Kay, 2026-12-10, 01 OD-11).
- Before publishing (T-503): add the MPL-2.0 LICENSE file and set `license = "MPL-2.0"` in the workspace `Cargo.toml`, add README and CONTRIBUTING, scan history for secrets and personal data, check licenses of bundled assets (fonts, Lucide).
- macOS first. A Windows/Linux port needs another WebView backend and replacements for objc2 features (find, downloads, content rules, data store, Keychain, Finder).

## 3 Component diagram

```mermaid
flowchart TB
  subgraph Main["Main thread (tao event loop)"]
    WIN["Window / Event loop"]
    TABS["Tab manager"]
    WVH["WebView host (wry)"]
    CHROME["Chrome UI (chrome WKWebView, HTML/CSS/JS)"]
    PAL["Command palette service"]
    PERM["Permissions manager"]
    BLK["Content blocker"]
    DLM["Download manager (WKDownload glue)"]
    IPC["IPC router"]
  end
  subgraph Store["Store thread"]
    DB[("SQLite: history, bookmarks, downloads, sessions, permissions")]
    SET[("settings.toml")]
    HB["History/Bookmarks store"]
    SS["Settings store"]
  end
  UPD["Updater (opt-in, later)"]

  CHROME <-->|"ipc postMessage / evaluate_script"| IPC
  IPC --> TABS
  IPC --> PAL
  IPC --> SS
  WIN --> TABS
  TABS --> WVH
  WVH --> PERM
  WVH --> BLK
  WVH --> DLM
  WVH --> HB
  PAL --> HB
  DLM --> HB
  HB --> DB
  SS --> SET
  BLK -. "compiled rule list" .-> WVH
  UPD -. "opt-in, off by default" .-> SS
```

| Component | Responsibility | Owns | Thread |
|---|---|---|---|
| Window / Event loop | tao window, resize, layout of two child WebViews, menu bar (FR-MENU-05), accelerators | NSWindow, layout rects | Main |
| Tab manager | Tab list, pin state, order, active tab, closed stack, session snapshot | Tab state (plain structs), WebView handles | Main |
| WebView host | Creates content WKWebViews (normal or nonPersistent store), navigation policy, error pages, JS injection (favicon, hover URL, media state), zoom, find | wry WebView objects, delegates | Main |
| Chrome UI | Sidebar, overlays, settings pages, history page, new tab page; renders from events | HTML/CSS/JS assets (`chrome/`) | WebKit (own process) |
| Command palette service | Ranks results over tabs, history, bookmarks, commands (FR-CMD-02/04); returns groups | Stateless logic | Main (queries store) |
| History / Bookmarks store | Writes visits and bookmarks, search queries, clear data | SQLite | Store thread |
| Download manager | Maps WK download events to DownloadProgress; path collision, quarantine; state in store | Download table rows, WKDownload refs | Main (delegate), Store (rows) |
| Permissions manager | Per-site decisions, prompt routing, persistence (FR-SEC-02/03) | `site_permissions` rows, in-memory pending requests | Main |
| Content blocker | Compile bundled rule list via `WKContentRuleListStore`; attach to content configs; per-site exceptions | Compiled rule list, exception table | Main |
| Settings store | Load, validate, migrate, atomic save of `settings.toml`; change events | Settings struct | Store |
| Updater | Opt-in version check (manual, and once a day at launch), sidebar banner (FR-MENU-03, FR-SET-07); no auto-install in MVP | Last-check time, newer release, dismissed release | Background, later |

---

## 4 Data model

### 4.1 SQLite schema (version 1)

All timestamps: INTEGER Unix epoch milliseconds (UTC). Text is UTF-8. Booleans: INTEGER 0/1 with CHECK.

```sql
CREATE TABLE history (
  id          INTEGER PRIMARY KEY,
  url         TEXT    NOT NULL CHECK (length(url) <= 2048),
  title       TEXT    NOT NULL DEFAULT '',
  visited_at  INTEGER NOT NULL,
  visit_count INTEGER NOT NULL DEFAULT 1 CHECK (visit_count >= 1)
);
CREATE INDEX history_visited ON history(visited_at DESC);
CREATE INDEX history_url ON history(url);           -- autocomplete (FR-NAV-05)

CREATE TABLE bookmark_folders (
  id        INTEGER PRIMARY KEY,
  name      TEXT    NOT NULL CHECK (length(name) BETWEEN 1 AND 200),
  parent_id INTEGER REFERENCES bookmark_folders(id) ON DELETE CASCADE,
  position  INTEGER NOT NULL DEFAULT 0,
  created_at INTEGER NOT NULL
);

CREATE TABLE bookmarks (
  id         INTEGER PRIMARY KEY,
  folder_id  INTEGER REFERENCES bookmark_folders(id) ON DELETE SET NULL,
  title      TEXT    NOT NULL DEFAULT '',
  url        TEXT    NOT NULL CHECK (length(url) <= 2048),
  position   INTEGER NOT NULL DEFAULT 0,
  created_at INTEGER NOT NULL,
  updated_at INTEGER NOT NULL
);
CREATE INDEX bookmarks_folder ON bookmarks(folder_id, position);

CREATE TABLE downloads (
  id             INTEGER PRIMARY KEY,
  source_url     TEXT    NOT NULL,
  target_path    TEXT    NOT NULL,                 -- absolute, unique after suffixing (FR-DL-03)
  filename       TEXT    NOT NULL,
  total_bytes    INTEGER,
  received_bytes INTEGER NOT NULL DEFAULT 0,
  state          TEXT    NOT NULL CHECK (state IN ('active','paused','completed','failed','cancelled')),
  error          TEXT,
  resume_data    BLOB,                             -- if WebKit provides it [U]
  started_at     INTEGER NOT NULL,
  finished_at    INTEGER
);

CREATE TABLE site_permissions (
  origin     TEXT    NOT NULL,                     -- scheme://host:port
  permission TEXT    NOT NULL CHECK (permission IN ('camera','microphone','location','notifications')),
  decision   TEXT    NOT NULL CHECK (decision IN ('ask','allow','block')),
  updated_at INTEGER NOT NULL,
  PRIMARY KEY (origin, permission)
);

CREATE TABLE site_zoom (
  origin TEXT PRIMARY KEY,
  zoom   REAL NOT NULL CHECK (zoom BETWEEN 0.25 AND 5.0)
);

CREATE TABLE session_tabs (                        -- replaced atomically on each save (NFR-REL-01)
  position          INTEGER NOT NULL,
  pinned            INTEGER NOT NULL DEFAULT 0 CHECK (pinned IN (0,1)),
  is_active         INTEGER NOT NULL DEFAULT 0 CHECK (is_active IN (0,1)),
  url               TEXT    NOT NULL,
  title             TEXT    NOT NULL DEFAULT '',
  interaction_state BLOB,                          -- WKWebView interactionState [U exact API]
  id                INTEGER NOT NULL UNIQUE,       -- added in spike S4: callers address tabs; duplicate ids roll the save back
  PRIMARY KEY (position)
);

CREATE TABLE closed_tabs (                         -- reopen stack, cap 25 (FR-TAB-01)
  id        INTEGER PRIMARY KEY,
  url       TEXT    NOT NULL,
  title     TEXT    NOT NULL DEFAULT '',
  closed_at INTEGER NOT NULL
);

CREATE TABLE search_engines (
  id           INTEGER PRIMARY KEY,
  name         TEXT    NOT NULL,
  keyword      TEXT    UNIQUE,
  url_template TEXT    NOT NULL CHECK (url_template LIKE 'https://%' AND instr(url_template, '{searchTerms}') > 0),
  is_default   INTEGER NOT NULL DEFAULT 0 CHECK (is_default IN (0,1))
);

CREATE TABLE favorites (                           -- new tab page tiles (FR-ADV-04), 6 max by app rule
  id       INTEGER PRIMARY KEY,
  title    TEXT    NOT NULL,
  url      TEXT    NOT NULL,
  position INTEGER NOT NULL
);

CREATE TABLE content_block_exceptions (            -- per-site toggle (FR-SEC-04)
  host TEXT PRIMARY KEY
);

CREATE TABLE schema_meta (                         -- optional; prefer PRAGMA user_version
  key   TEXT PRIMARY KEY,
  value TEXT NOT NULL
);
```

Notes:
- Private window writes nothing to these tables (FR-SEC-06).
- Passwords (FR-SEC-07, P2) live in the operating system's secure storage (macOS Keychain in 1.0.0), not in SQLite.
- Cookies and cache belong to WebKit's `WKWebsiteDataStore`, not to Lethe's DB. FR-HIS-03 clears them through the data store API, and deletes matching `history` rows in SQL.
- Migration `user_version = 1` is this schema. Later versions add tables; `user_version = 4` adds `session_icons(position, icon)` for the icons of restored tabs; `user_version = 5` adds `ui_state(key, value)` for which bookmark folders are open and the folder used last. Folders nest through `parent_id`; the top-level folder named `Bookmarks` holds what has no folder and is drawn as the top level of the sidebar tree (`chrome/tree.js`). A folder cannot be moved into its own subtree, and deleting one deletes its content.

### 4.2 Settings schema (`settings.toml`, schema_version = 1)

```toml
schema_version = 1

[general]
startup        = "restore"        # restore | newtab | home   (FR-TAB-10, FR-SET-02)
home_page      = "lethe://newtab"  # https URL or lethe://newtab
open_links_in = "new_tab"          # new_tab | current_tab
spellcheck     = true
developer_mode = false             # U-17: pages inspectable, View > Web Inspector; or --developer for one run
language       = "system"          # BCP 47 tag or "system"

[search]
default_engine = "google"      # keyword in search_engines table (FR-SET-04)
suggestions    = true              # read from old files, unused in 1.0.0

[appearance]
sidebar_width  = 260               # 84 (icon mode) or 220..=360 (FR-TAB-09, U-14, U-20)
sidebar_collapsed = false
density        = "comfortable"     # comfortable | compact (FR-SET-03)

[sidebar]
auto_hide      = "never"           # never | on_hover (FR-SET-05)
close_behavior = "next"            # next | previous ("none" is read as next)
pinned_links_new_tab = true        # FR-SET-05
auto_pip       = false             # U-16: playing video goes to Picture in Picture on tab switch

[privacy]
content_blocking = true            # FR-SEC-04
https_first      = true            # FR-NAV-07
block_youtube_ads = true           # U-18; works only while content_blocking is on
crash_reports    = false           # FR-SEC-08, opt-in

[sites]                            # U-27 Settings > Sites
block_camera     = false           # true refuses sites never answered; a site's own answer wins
block_microphone = false
block_location   = false
default_zoom     = 100             # percent, 50..=300; sites without their own zoom follow it

[performance]
sleep_enabled        = true        # FR-TAB-13
sleep_after_minutes  = 30
never_sleep          = []
keep_localhost_awake = true
memory_on_hover      = true        # FR-TAB-15

[passwords]
offer_to_save = true
never_save = []                    # FR-SEC-07: origins answered "Never"; no secrets

[downloads]
directory      = "~/Downloads"     # FR-DL-01
warn_executables = true            # FR-DL-04

[updates]
check_enabled  = false             # NFR-SEC-02: opt-in only
```

Validation on load:
- Unknown key in known section: warn and ignore. Unknown `schema_version`: refuse to overwrite; open in read-only defaults and show a Toast (FR-MENU-03).
- Values outside range: replace with default and log a `tracing::warn!`.
- Migrations are pure functions `v(n) -> v(n+1)` applied in order, then atomic write.

---

### 4.3 Proposed additions for 1.0.0 (not implemented)

Check the current schema version in code before migrating (the tracker mentions a SQLite v2 store).

```sql
CREATE TABLE archived_tabs (
  id          INTEGER PRIMARY KEY,
  url         TEXT    NOT NULL,
  title       TEXT    NOT NULL DEFAULT '',
  archived_at INTEGER NOT NULL
);
```

```toml
[performance]
sleep_enabled        = true
sleep_after_minutes  = 30
never_sleep          = []
keep_localhost_awake = true
memory_on_hover      = true

[appearance]               # additions to the existing section
address_bar_position = "top"       # always top; an old "sidebar" is read as top
show_full_url        = true

[privacy]                  # addition to the existing section
crash_reports        = false

[tabs]
archive_after_days   = 7
confirm_close_many   = true
```

## 5 Security model

### 5.1 Process isolation and app hardening

| Control | Design | Note |
|---|---|---|
| Web content isolation | WebKit multi-process sandbox (WebContent, Networking) provided by WebKit | Lethe does not configure it [I] |
| App hardened runtime | `codesign --options runtime` for release | Required for notarization (§7.4) |
| App entitlements | None required for WKWebView in Developer ID distribution [I]; add `com.apple.security.network.client` only if sandbox is adopted | Keep minimal |
| App sandbox | Not in MVP (Developer ID). Re-evaluate for Mac App Store, which is not a goal | [I] |
| JIT entitlements | Not needed (no CEF). If CEF were chosen, `allow-jit` etc. would be required [V Tauri CEF docs] | Another reason ADR-001 favors WKWebView |

### 5.2 Chrome WebView

- Loads only from the app's custom scheme (`lethe://ui/...`) [U API name, verify in S3: wry custom protocol]. No remote content, ever.
- Content-Security-Policy meta tag (also sent as response header from the custom protocol handler):

```
default-src 'none';
script-src 'self';
style-src 'self';
img-src 'self' data: lethe:;
font-src 'self';
connect-src 'none';
frame-src 'none';
object-src 'none';
base-uri 'none';
form-action 'none';
```

- `navigation_handler` for chrome allows only `lethe:` URLs; everything else is cancelled.
- `new_window_req_handler` denies all (chrome never opens windows).
- IPC accepts only messages whose origin is `lethe://ui`; the `Request` URL is checked (S3). Messages over 64 KiB rejected. Schema validation per §2.4.1.
- No `eval`, no `innerHTML` with data from IPC (use `textContent`), to keep XSS risk at zero even if a bug leaks web data into chrome. Titles and URLs from web pages are untrusted text.

### 5.3 URL and navigation sanitization

| Input | Rule |
|---|---|
| Address bar text (FR-NAV-01) | Trim; reject > 2048 chars; if it parses as absolute URL with allowed scheme, navigate; if it looks like a host (contains a dot, no spaces), add `https://`; else search with default engine (percent-encoded) |
| Top-level scheme allow-list | `https`, `http` (upgraded to https when `https_first`), `about:blank`, `lethe` (internal pages only), and `file:` for HTML pages in a folder the app itself opened (below) |
| Blocked from web content | `javascript:` and `data:` top-level navigations, `file:`, `lethe:` (chrome only) |
| Local HTML pages | An `.html`/`.htm`/`.xhtml` file handed over by macOS is loaded with `loadFileURL`, read access limited to its folder. Only addresses the app loads add a folder; a page cannot open a `file:` address in a new tab |
| External schemes (`mailto:`, `tel:`, others) | Ask via chrome prompt, then `NSWorkspace.open`; never auto-launch |
| Link targets with `target=_blank` / `window.open` (wry `new_window_req_handler`) | Open as new tab (FR-TAB-01), deny popups without user gesture [U exact WebKit behavior] |
| Downloads | Filename sanitized: strip `/`, control chars, leading dots; max 255 bytes; collision suffix `name (2).ext` (FR-DL-03) |
| Hover URL (FR-NAV-08) | Displayed as text only |

Parsing uses the `url` crate [U version] rather than hand-written parsers.

### 5.4 Permission mediation (FR-SEC-02, FR-SEC-03)
Built 2026-12-10.
- Camera and microphone: `permissions.rs` (platform) is the `WKUIDelegate` method `requestMediaCapturePermissionForOrigin:` and forwards every other delegate call to wry's delegate. wry's own delegate grants everything, so it must stay wrapped.
- Location: WebKit has no public permission callback, so a page script replaces `navigator.geolocation` and CoreLocation (`objc2-core-location`) supplies the position. Main frame of secure pages only; frames are refused. The requesting origin comes from WebKit, never from the page. CoreLocation is stopped when nothing waits. WebKit's private geolocation SPI is not used.
- Rules are pure code in `lethe-core::permissions`: saved Block denies, saved Allow grants, otherwise ask. An embedded origin is stored as `frame^page`. Private windows keep answers in memory and take only Block from the saved list.
- The prompt is a chrome dialog; the request waits in a queue and is dropped when the page navigates, sleeps or closes.
- Developer ID signing needs the camera, audio-input and location entitlements (`scripts/package_release.sh`); `Info.plist` holds the usage descriptions.
- Revoke from Site info (FR-SEC-01) deletes the row.

### 5.5 Certificate errors (FR-SEC-05, FR-NAV-03)
- Default WebKit behavior: invalid certificate fails the navigation. Lethe shows the certificate error page (layout in PRD 13.3) with "Go back" as primary and "Advanced" as ghost (FR-SEC-05).
- "Advanced > proceed" is a per-host, in-memory allow entry, applied in the authentication challenge handler (objc2 delegate) [U exact flow], reset on quit, never persisted, never applied to HSTS-preloaded hosts [U, verify in S6]. If this is not feasible in M1, ship "Go back" only and flag FR-SEC-05 partial.
- Address bar lock state derived from scheme and load-time trust result (FR-NAV-03).

### 5.5a Error page content (FR-ERR-01..04, FR-SEC-05; PRD 13.3)
One template renders every error page from: title, message, ordered actions, and a list of rows (label, value, failed flag). No icon assets are needed.

| Case | Source | Code shown |
|---|---|---|
| Offline | `NSURLErrorDomain` −1009, −1005; offers Diagnose (`diagnose.rs`: `route`, `scutil --proxy`, DNS lookup) | the code received |
| Unreachable | `NSURLErrorDomain` −1003, −1001, −1004 | the code received |
| Certificate | `NSURLErrorDomain` −1200 range | the code received |
| Crashed | `webViewWebContentProcessDidTerminate` | none; reason text |

- Classification is in `cert_error::classify_url_error` (read 2026-12-09): `NSURLErrorDomain` −1009 and −1005 are offline; −1201 to −1204 are certificate errors; −999 (cancelled) and `WebKitErrorDomain` 102 show no page; every other `NSURLErrorDomain` code is unreachable (for example −1003, −1001, −1004).
- The page is built by `cert_error::render_error_page(kind, address, code, cert, can_go_back, advanced)`. `Ev::NavigationFailed` carries the code string (`format_error_code`, for example `NSURLErrorDomain −1003`; since T-104 (2026-12-10) a server's 404 response is passed to Wry and shown as sent, so there is no `HTTP 404` code; was: `HTTP 404` for a 404 response); without a code the Error row is left out.
- Page links use the `lethe://err/*` and `lethe://cert-error/*` addresses; the navigation delegate cancels them and sends `Ev::ErrorAction` (Retry, Back, Search instead, Close tab, Advanced, Proceed).
- Escape the address and any server-supplied text before putting it in the page.
- Certificate detail and network checks are feasible (T-007, §9.2, tracker B-15): the failed navigation's `NSError` carries the peer `SecTrust` under `NSURLErrorFailingURLPeerTrustErrorKey`; `SecTrustEvaluateWithError` gives the reason code, and the chain gives subject, issuer and validity dates [P]. Network checks for FR-ERR-04 need no extra permission: path status and interface type (`NWPathMonitor`), proxy settings (`CFNetworkCopySystemProxySettings`) and a DNS lookup of the failed host (`getaddrinfo`) [P]. The Wi-Fi network name is not shown (it needs Location access).
- Certificate rows (built, T-103, `cert_trust.rs`): for a certificate error the delegate reads that `SecTrust`, takes its chain and sends a `CertReport` in `Ev::NavigationFailed`. The chain is re-evaluated on new `SecTrust` objects with network fetching off; WebKit's trust decision is never changed. (1) Basic X.509 against the Mac's roots: −67843 means "issuer not trusted". (2) Basic X.509 with the chain's last certificate as anchor: −67818 expired, −67819 not valid yet. (3) TLS policy for the host with the same anchor: −67602 name mismatch. Known limit (seen with test certificates 2026-12-10): when the TLS policy meets another failure first (validity period too long, −67901; wrong key usage, −67609), a name mismatch is not reported and the page shows the certificate's name instead. Uses `objc2-security` and `objc2-core-foundation`, already built through `objc2-web-kit`.

### 5.5b HTTPS first (FR-NAV-07)
Built 2026-12-10. The navigation delegate cancels a main-frame `http://` load before it is sent (`https_first.rs`) unless the host is local (`lethe-core::https`) or the user chose to continue (in memory, normal and private lists apart). The app then tries `https://` (clicked links) or shows the warning page. A redirect back to HTTP is not a click, so it cannot loop. Known limit: continuing after a blocked form submission loads the address without the form data.

### 5.6 Content blocking (FR-SEC-04)
- Bundled JSON rule list in Safari content-blocker syntax, compiled at first launch and cached by `WKContentRuleListStore.default()` [V Apple]. Compiled rule lists are added to content WebView configurations via `WKUserContentController` [V Apple].
- Per-site exception: add `unless-domain` trigger for the host, or recompile a per-host list cached by host [U, S4]. Chrome WebView is not filtered by content rules; it has no remote content anyway.
- Rule list updates ship with app releases in MVP. No downloadable filter lists (PRD §9).

### 5.7 Private window (FR-SEC-06)
- Each private window uses `WKWebsiteDataStore.nonPersistent()` [V Apple]; a separate instance per private window so windows don't share cookies.
- Nothing written to SQLite, settings, or session.
- Closing the private window drops the store; verify in S6 that no cookies or cache survive on disk.
- Downloads from private windows are saved to the chosen folder as user files. Their list lives in memory, is shown only in private windows and ends with the last one; nothing about them, nor the zoom chosen there, is written to the profile.

### 5.8 Unsafe Rust (NFR-SEC-01)
- `lethe-core` and `lethe-app`: `#![forbid(unsafe_code)]`.
- `lethe-platform-macos`: `#![deny(unsafe_code)]` at crate root; each `unsafe` block carries `// SAFETY:` and `#[allow(unsafe_code)]` on that block. Many objc2 WebKit/AppKit methods are `unsafe fn` [V objc2-web-kit docs], so this crate will have real unsafe code. Keep it small (target < 300 lines).
- Dependencies may contain unsafe; `cargo audit` covers advisories, not unsafe usage.

### 5.9 Supply chain
- Commit `Cargo.lock` (binary crate). Pin wry/tao/objc2 minor versions with `=` in workspace `Cargo.toml` after S1.
- `cargo audit` in CI (§7.3) on every push and before release (NFR-SEC-01).
- Later (P2): `cargo vet` to record reviews. Motivation: 2026 supply-chain incidents on crates.io were reported in search results [V thehackernews 2026-08, safeguard.sh 2026-11]; treat new crates as needing justification.

### 5.9a Saved passwords (FR-SEC-07, built 2026-12-10)
- Rules are in `lethe-core::passwords` behind the `SecretStore` trait; `Secret` never prints its value. The macOS backend is `keychain.rs`: generic password items, service `app.lethebrowser.Lethe.passwords.<profile id>`, account = JSON of origin and user name.
- Only HTTPS origins and loopback HTTP origins can hold a login.
- `autofill.rs` adds a script and a message handler in the named content world `lethe-passwords`, main frame only. The page cannot see or call them. The origin is taken from WebKit, not from the message.
- A fill passes the password as an argument to `callAsyncJavaScript` and the script refuses if `location.origin` is not the login's origin.
- Fill, show and copy first ask for Touch ID or the Mac password (`LAContext`, `deviceOwnerAuthentication`); a refusal or no answer does nothing. A copy is marked as concealed for clipboard managers.
- Passwords reach the chrome WebView only when the user shows or types one. Rejected chrome messages are logged by kind only.
- Ad-hoc signed builds: macOS may ask for Keychain access again after a rebuild.

### 5.9b Developer mode and YouTube ads (built 2026-12-15)
- Developer mode (U-17, `developer.rs`): with `general.developer_mode` or `--developer`, page views are built with wry's `with_devtools` (feature `devtools`) and open views get `isInspectable` and the `developerExtrasEnabled` preference. View > Web Inspector (⌥⌘I) calls wry `open_devtools`, a private WebKit call; the item is disabled while the mode is off. Chrome views are never inspectable.
- YouTube ads (U-18, `youtube_ads.rs`): the bundled rule list cannot block ads that YouTube serves itself. A page-world script on `youtube.com` and `youtube-nocookie.com`, in every frame, removes ad fields (`adPlacements`, `adSlots`, `playerAds`, `adBreakHeartbeatParams`) from `JSON.parse`, `Response.json` and `ytInitialPlayerResponse`, hides ad slots with CSS, and skips an ad that still starts. It acts only while `window.__letheYtAds` is true; that flag is a separate user script added after it, so a new flag added on a settings change wins on the next load and is set on the open page at once. YouTube changes often, so this needs periodic checks.
- Picture in Picture on tab switch (U-16): `evaluateJavaScript` counts as a user gesture, so `requestPictureInPicture` works when leaving a tab; returning exits only a Picture in Picture that Lethe started (`data-lethe-pip`).

### 5.10 Telemetry and network (NFR-SEC-02)
- No analytics SDK and no usage telemetry. Crash reports (FR-SEC-08) are opt-in and off by default. Reports are written locally (in the Lethe data folder); when the switch is on, Lethe offers at the next launch to send one by email: it opens a draft in the user's mail app with the report attached (`NSSharingService` compose-email service) and sends nothing itself (01 OD-17). If the draft cannot be opened, a toast gives the path of the saved report. A server may replace email later. The project address is not set yet (`CRASH_REPORT_EMAIL`). Reports must not contain page addresses, form data or credentials.
- Only network calls: user navigation, and the opt-in update check (`updates.check_enabled`): one request to the latest-release API of the repository named at build time (`LETHE_RELEASE_REPO`), when the button is pressed. Documented in About page.

---

## 6 Mapping: PRD requirements to components and feasibility

Feasibility: green = standard public API or Cora-owned logic; yellow = works with workaround or needs spike; red = not reachable in MVP without major work or a missing API.

### 6.1 Functional requirements

| FR-ID | Component | Technical approach | Feasibility | WKWebView limitation / note |
|---|---|---|---|---|
| FR-NAV-01 | Palette/Navigate command, Tab manager | `Navigate{input}` to `url` parse + search URL; load via WebView host | green | None |
| FR-NAV-02 | WebView host | `goBack`/`goForward`/`reload`/`stopLoading`; `canGoBack`/`canGoForward` via KVO | green | Needs objc2 KVO or wry extension; KVO is standard |
| FR-NAV-03 | WebView host, Chrome | Scheme-based lock; load-time trust from challenge | yellow | Current-page cert chain not public [U] |
| FR-NAV-04 | Window (menu accelerator), Chrome | Cmd+L accelerator to chrome focus + select all | green | None |
| FR-NAV-05 | Palette service, History store | Prefix query on `history.url`/`title` + bookmarks + open tabs | green | None |
| FR-NAV-06 | WebView host (title KVO, JS injection for favicon) | Title from `WKWebView.title` KVO; address via injected script, download by `favicon.rs` | yellow | No public favicon API [I] |
| FR-NAV-07 | WebView host navigation policy | Rewrite `http` to `https` on first try; interstitial on failure | green | Cancel-and-retry logic in delegate |
| FR-NAV-08 | WebView host, native label | The app asks the page on screen for `a:hover` every 0.9 s, only after the pointer has moved or while a link is shown, and draws the address in an `NSView` above the page (`hover.rs`); the interface views cannot draw over a page | yellow | A page that scrolls under a resting pointer updates only after the pointer moves, unless a link was already shown |
| FR-NAV-09 | Window/Layout, Chrome | Second chrome region above the content card while the sidebar is open; with the sidebar hidden the sidebar chrome view draws the same row (view height 8 + 48 px, content from y 56). Popovers are positioned in the full-window chrome view by CSS offsets from the toolbar geometry. Page-area overlays (History and the like, Tab overview) raise the toolbar view above the chrome overlay (`Views::set_page_overlay`); Rust sends `internal_page` with the `lethe://` address and `close_panels` when navigation takes the overlay down. The focused split pane gets an accent layer border | yellow | Overlay and bounds rules from §2.2.1 |
| FR-TAB-01 | Tab manager | Create/close; closed stack in memory and session | green | None |
| FR-TAB-02 | Chrome UI, Tab manager | Vertical list rendered from `TabsChanged` | green | None |
| FR-TAB-03 | Chrome UI, Tab manager | Pinned grid; `TabPin` command; persisted in session | green | None |
| FR-TAB-04 | WebView host, Chrome | Spinner from `loading` KVO; audio/unread via injected media scan | yellow | Audio-playing state not in public API [U] |
| FR-TAB-05 | Chrome UI, Tab manager, WebView host | Context menu commands; mute via JS | yellow | "Move to new window" requires reparenting WebView between windows [U, S2]; mute via JS only [U] |
| FR-TAB-06 | Chrome UI, Tab manager | Drag events in HTML; `TabMove` command | green | None |
| FR-TAB-07 | Window menu accelerators | Cmd+1..9 and Cmd+Shift+[ ] as menu items | green | None |
| FR-TAB-08 | Window/Layout, Chrome | Collapse toggles chrome width; hover-edge peek as overlay | green | Overlay rules from §2.2.1 |
| FR-TAB-09 | Settings store, Layout | `sidebar_width` read; fixed 260 px in MVP | green | None |
| FR-TAB-10 | Tab manager, Store | `session_tabs` replaced on change (debounced 500 ms); restore on start | green | interaction_state API to confirm [U, S4] |
| FR-TAB-11 | Chrome UI, WebView host | Grid of tab cards; thumbnails via `takeSnapshot` [U] | green | Snapshot API name to confirm |
| FR-TAB-13 | Tab manager, WebView host | Timer and discard (ADR-005) | yellow | Form input lost unless the tab is skipped |
| FR-TAB-14 | Tab manager, Settings | Host matching | green | Audio detection uses a private WebKit flag |
| FR-TAB-15 | WebView host, Chrome | Process sampling (`_webProcessIdentifier` + `proc_pid_rusage`) | yellow | Feasible [P] (§9.2 T-006); depends on a private WebKit property, fallback is the total only |
| FR-TAB-16 | Tab manager, Store | `archived_tabs` | green | None |
| FR-TAB-17 | Chrome UI | Confirm dialog | green | None |
| FR-TAB-12 | Tab manager, `lethe-core::sleep` | Poll the pressure level; `SleepTracker::due_under_pressure` picks tabs (warning: one idle 10 min, every 2 min at most; critical: three idle 60 s; never the tab just left), the page check decides. Limits are per window | green | Level 2 (warning) read on this Mac during normal use; a change of level was not provoked (`memory_pressure -S` needs root) |
| FR-CMD-01 | Chrome overlay, Window layout | Chrome expands to full window with scrim; Esc closes | yellow | Overlay hit-testing validated in S3 |
| FR-CMD-02 | Palette service, Chrome | Grouped ranked results; keyboard nav in HTML | green | None |
| FR-CMD-03 | Palette service | Command registry with shortcut strings from the single shortcut table | green | None |
| FR-CMD-04 | Palette service, Tab manager | Tab result calls `TabActivate` instead of opening | green | None |
| FR-FIND-01 | WebView host, Chrome | `findString` for navigation; `n of m` via injected TreeWalker count | yellow | `WKFindResult` has only `matchFound`; count not in API [V/I] |
| FR-FIND-02 | WebView host | `WKFindConfiguration.caseSensitive` | green | None |
| FR-DL-01 | Download manager | wry download handlers; WKDownload delegate for progress; pause/resume | yellow | Completed path empty on macOS [V]; pause/resume API not confirmed [U] |
| FR-DL-02 | Download manager, Chrome | Popover list from `downloads` table; events for progress | green | Depends on FR-DL-01 progress source |
| FR-DL-03 | Download manager | `create_new` open mode; numeric suffix loop | green | None |
| FR-DL-04 | Download manager | Extension check before open; quarantine xattr set on file [U, S5] | yellow | Quarantine behavior of WKDownload not verified |
| FR-HIS-01 | WebView host, Store | Record on `didFinish` (title, URL, time), skip private | green | None |
| FR-HIS-02 | Chrome UI, Store | Search, day grouping in SQL, delete row | green | None |
| FR-HIS-03 | Store, WebView host | Delete rows by range; `WKWebsiteDataStore` removal by types and date [U exact call] | green | Data-removal API class verified, method name to confirm [U] |
| FR-HIS-04 | Window accelerator | Cmd+Y opens `lethe://history` | green | None |
| FR-BKM-01 | Chrome popover, Store | Save/Cancel/Remove; folder select | green | None |
| FR-BKM-02 | Chrome UI, Store | Folder list with counts; edit/delete | green | None |
| FR-BKM-03 | Import service (P2) | Chrome/Arc `Bookmarks` JSON and Safari plist; history from `History` / `History.db`, read from a copy in Lethe's folder that is removed afterwards (`lethe-store::import`) | yellow | Safari needs Full Disk Access; format may change |
| FR-SEC-01 | Chrome popover, WebView host | Scheme, certificate facts from `serverTrust`, cookie count via `WKHTTPCookieStore`, site-settings link | green | None |
| FR-SEC-02 | Permissions manager | Per-site table; revoke | yellow | Notifications unverified [U] |
| FR-SEC-03 | Permissions manager, Chrome | Prompt on `WKUIDelegate` media-capture callback; device list via AVFoundation [U] | yellow | Device picker is Lethe UI, not WebKit |
| FR-SEC-04 | Content blocker | Bundled rule list; `unless-domain` per-site exceptions | green | Rule count limits [U] |
| FR-SEC-05 | WebView host, error page | Error page on failed navigation; proceed via challenge handler (§5.5) | yellow | Advanced proceed flow [U, S6] |
| FR-SEC-06 | WebView host, Store | `nonPersistent` store; no DB writes | green | Verify no disk residue in S6 |
| FR-SEC-07 | Core rules, Platform, Chrome | `SecretStore` trait with a Keychain backend; isolated `WKContentWorld` script; LocalAuthentication; own Passwords page and dialogs (§5.9a) | green | Built 2026-12-10; main frame only; logins inside iframes are not offered |
| FR-SEC-08 | Settings, crash handler | Local report first; mail draft with the report attached, sent by the user, only when enabled | yellow | Project email address not set; attachment through the compose-email sharing service not yet tried [U] |
| FR-MENU-01 | Window menu, WebView host | Menu items: zoom, print (`printOperation(with:)`), save, view source [U] | green | Print supported macOS 11+ [V] |
| FR-MENU-02 | Chrome popover, AppKit share | `NSSharingServicePicker` for AirDrop/Mail/Messages; QR via Core Image [U] | green | Needs objc2-app-kit call; `unsafe` in platform crate |
| FR-MENU-03 | Notice view and chrome banner | Toasts have their own small web view (`chrome/toast.html`, `toast.rs`) at the bottom right, made for the first notice and removed with the last; it reports its height with `toast_layout`. Banner state in `update_state.json`; native room above the page when the sidebar is hidden | yellow | No release repository named yet, so builds make no request |
| FR-MENU-04 | WebView host, Store | `pageZoom` per origin in `site_zoom` | green | None |
| FR-MENU-05 | Window (AppKit menu) | Native `NSMenu` via objc2-app-kit or `muda` crate [U] | yellow | Menu wiring is manual; `muda` unverified |
| FR-SET-01 | Chrome UI | Settings as `lethe://settings/*` pages in chrome WebView, or separate window | green | None |
| FR-SET-02 | Settings store, Platform | Default browser via `NSWorkspace`; links from other apps arrive as `application:openURLs:` (tao `Event::Opened`); spell checking by setting `spellcheck="false"` on the page root | green | A page element that sets its own `spellcheck` keeps it |
| FR-SET-03 | Chrome UI, Settings store | Appearance page; dark-only note | green | None |
| FR-SET-04 | Settings store, Store | `search_engines` CRUD | green | None |
| FR-SET-05 | Chrome UI, Settings store, Platform | Navigation delegate cancels a clicked link that leaves a pinned tab's site and opens a new tab; `TabManager` picks the tab below or above | green | Links followed by page scripts navigate in place |
| FR-SET-06 | Chrome UI | Static shortcut list from table; remap in P2 | green | None |
| FR-SET-07 | Chrome UI, Updater | About page; opt-in check (§5.10) | green | Update check needs HTTP client [U]; decide tokio/ureq in M4 |
| FR-SET-08 | Settings store | TOML with `schema_version`; atomic write (§4.2) | green | None |
| FR-SET-09 | Chrome UI, Settings store | New section | green | None |
| FR-SET-10 | Store, WebView host | Per-profile data store | yellow | [U] on macOS 14 |
| FR-SET-11 | Chrome UI, Settings store | `[downloads]` keys | green | None |
| FR-SET-12 | Store | HTML and TOML export | green | None |
| FR-SET-13 | Chrome UI | Static links, open on click | green | Repository URL not chosen |
| FR-SET-14 | Chrome UI, Settings store | `address_bar_position`, `show_full_url` | green | None |
| FR-ONB-01 | Chrome UI, Platform | Onboarding pages; default browser step | yellow | Default browser prompt is OS-driven [I] |
| FR-ONB-02 | Importers, Chrome | Progress events | green | None |
| FR-ADV-01 | Window layout, WebView host | Two content WebViews side by side; native `NSView` divider in the 8 pt gap; a local `NSEvent` monitor focuses the clicked pane (pages have no channel to the app) | green | Two active WebViews: memory cost (§10) |
| FR-ADV-02 | DROPPED 2026-12-03 (no AI features) | none | n/a | Not built (A5 closed) |
| FR-ADV-03 | WebView host | Use page PiP API (`requestPictureInPicture`) with WebKit support check | yellow | WKWebView macOS PiP availability [U, S2/M4] |
| FR-ADV-04 | Chrome UI, Store | New tab page; favorites table (max 6) | green | None |
| FR-ERR-01 | WebView host, error page | Map `NSURLErrorNotConnectedToInternet` to `lethe://error/offline` | green | None |
| FR-ERR-02 | WebView host, error page | Map host-not-found to the error page; HTTP 404 responses are shown as the server sent them (01 OD-15, T-104) | green | None |
| FR-ERR-03 | WebView host | `webViewWebContentProcessDidTerminate` to crashed page with Reload | green | Delegate method name to confirm [U] |
| FR-ERR-04 | Platform, Chrome | Route, proxy and DNS checks on click (`diagnose.rs`) | green | Built 2026-12-10; user-initiated only; no Wi-Fi name or signal |

### 6.2 Non-functional requirements

| NFR-ID | Component | Technical approach | Feasibility | Note |
|---|---|---|---|---|
| NFR-PERF-01 | Window, Store, WebView host | Lazy content WebView creation; chrome first; no sync DB reads before first paint | yellow | Measure in §10; WebKit process spawn cost unknown [U] |
| NFR-PERF-02 | Chrome UI, IPC | CSS transforms; IPC budget; no layout thrash | yellow | Multi-process compositing latency; S3 |
| NFR-PERF-03 | Process measurement | Footprint of chrome-related processes with 1 tab | yellow | Target set after M1 baseline (PRD) |
| NFR-SEC-01 | All crates | `forbid`/`deny(unsafe_code)` split (§5.8) | yellow | objc2 calls are `unsafe fn`; keep small |
| NFR-SEC-02 | Settings, Updater | No analytics SDK; opt-in update check and crash reports | green | None |
| NFR-A11Y-01 | Chrome UI | ARIA roles, focus order, keyboard-first; VoiceOver test | yellow | WKWebView AX for HTML chrome is standard but needs manual VO test [I] |
| NFR-UX-01 | Chrome UI | Tokens to CSS variables; `color-scheme: dark`; SF Pro Rounded via `ui-rounded, system-ui` font stack | green | Page content colors are not controlled by Lethe |
| NFR-REL-01 | Store, Settings store | WAL, `synchronous=FULL`, atomic rename for TOML, debounced session | green | None |
| NFR-PLAT-01 | Build | `aarch64-apple-darwin` target; universal P2 | green | None |
| NFR-COMPAT-01 | WebView host (`user_agent.rs`) | Set Safari's user agent on every content view; version read from the installed Safari, fallback constant | green | Sites that probe features can still differ; the interface views keep the WebKit default |
| NFR-DIST-01 | Packaging | Developer ID signing, notarytool, stapled DMG (§7.4) | green | Requires Apple Developer account [U: owner/cost not checked] |
| NFR-PERF-04 | Tab manager, measurement scripts | Sleep inactive tabs; measure footprint | yellow | Depends on ADR-005 |
| NFR-OSS-01 | Repository | License, guides, secret scan | green | MPL-2.0 chosen; LICENSE file not added yet |

Coverage check: 81 FR rows and 14 NFR rows, one row per PRD ID.

---

## 7 Project structure, standards, CI, build

### 7.1 Cargo workspace layout (start small; split only when boundaries prove useful)

```
lethe-browser/
├── Cargo.toml            # [workspace] members, shared [workspace.dependencies] pins
├── Cargo.lock            # committed
├── rust-toolchain.toml   # channel = "stable", components = ["rustfmt", "clippy"]
├── crates/
│   ├── lethe-app/         # bin: main(), tao event loop wiring, menu, window layout
│   ├── lethe-core/        # lib: tab manager, nav policy, URL sanitize, palette logic,
│   │                     #      IPC schema (serde), settings model, permissions logic
│   │                     #      (#![forbid(unsafe_code)], no wry/objc2 deps)
│   ├── lethe-store/       # lib: rusqlite schema + migrations, store thread, TOML settings
│   └── lethe-platform-macos/  # lib: wry WebView host, WKDownload, WKContentRuleList,
│                             #      WKWebsiteDataStore, find, print, objc2 glue
│                             #      (#![deny(unsafe_code)], SAFETY notes)
├── chrome/               # HTML/CSS/JS assets (no bundler in MVP); tokens.css from Figma
├── assets/               # Info.plist template, entitlements.plist, AppIcon.icns, content-blocker.json
├── packaging/            # build-app.sh, make-dmg.sh, notarize.sh (§7.4)
├── tests/                # integration/self-check scripts (if not in crate tests)
└── docs/                 # PRD, TRD, test plans, progress tracker
```

Rationale:
- Four crates from M0 enforce the `unsafe` boundary and keep `lethe-core` testable without a display.
- If M0 finds a crate adds no boundary value, merge it. Do not add crates for future features.
- Chrome assets are plain files: no npm, no bundler. Add one only if CSS/JS size makes it necessary [I].

### 7.2 Coding standards
- `rustfmt` default settings; `cargo fmt --check` in CI.
- `cargo clippy --workspace --all-targets -- -D warnings`.
- Errors: `thiserror` enums in library crates; `anyhow` only in `lethe-app` (NFR-SEC-01 and minimal deps).
- No `unwrap()`/`expect()` outside tests and `main` startup; user input and I/O always return `Result`.
- `unsafe` only in `lethe-platform-macos`, each block with `// SAFETY:` (NFR-SEC-01).
- New dependency requires a one-line justification in the PR and a check that std/platform cannot do it.
- Every public function in `lethe-core` with non-trivial logic has an assert-based or unit test.
- Logging via `tracing` macros; no `println!` in shipped code.
- Commit message style: imperative, scope prefix (e.g. `store: add session table`).

### 7.3 CI (GitHub Actions, macOS arm64 runner, plus local script)

Workflow outline (`.github/workflows/ci.yml`, to be written in M0; not created in this task):

| Step | Command | Gate |
|---|---|---|
| Toolchain | `rustup show` (reads `rust-toolchain.toml`) | Stable >= MSRV of tao 0.38.0, which is Rust 1.92 [V tao changelog] |
| Format | `cargo fmt --all -- --check` | Fail on diff |
| Lint | `cargo clippy --workspace --all-targets -- -D warnings` | Fail on any warning |
| Test | `cargo test --workspace` | Fail on failure |
| Audit | `cargo install cargo-audit --locked` (0.23.0 [V]) then `cargo audit` | Fail on advisory (NFR-SEC-01) |
| Build | `cargo build --release -p lethe-app` | Artifact upload |

Local equivalent: `scripts/check.sh` runs the same commands. A pre-push hook is optional.

macOS GUI tests (S1 to S6) cannot run headless in CI with reliable WebKit behavior [I]. They run locally as spike binaries and are recorded in the progress tracker (06-PROGRESS-TRACKER.md). CI covers compile, lint, unit tests, and audit only.

### 7.4 Build, sign, notarize, DMG (described, not executed)

1. Build: `cargo build --release --target aarch64-apple-darwin -p lethe-app`.
2. Assemble bundle: `Lethe.app/Contents/MacOS/lethe-app`, `Contents/Info.plist` (`LSMinimumSystemVersion` 14.0 per A3, `CFBundleURLTypes` for http/https for default-browser support, `NSHighResolutionCapable` true), `Contents/Resources/Lethe.icns`, `chrome/` assets embedded in the binary or copied to Resources.
3. Sign inside-out (no nested code in MVP):
   `codesign --force --options runtime --timestamp --entitlements assets/entitlements.plist --sign "Developer ID Application: <Name> (<TEAMID>)" Lethe.app`
4. Verify: `codesign --verify --deep --strict --verbose=2 Lethe.app` and `spctl --assess --type execute -vv Lethe.app`.
5. DMG: stage `Lethe.app` and an `/Applications` symlink, then `hdiutil create -volname Lethe -srcfolder staging -ov -format UDZO Lethe.dmg`; sign the DMG with the same identity.
6. Notarize: store credentials once with `xcrun notarytool store-credentials lethe-notary ...`, then `xcrun notarytool submit Lethe.dmg --keychain-profile lethe-notary --wait`.
7. Staple and check: `xcrun stapler staple Lethe.dmg`; `spctl --assess --type open --context context:primary-signature -vv Lethe.dmg`.
8. Release gate: NFR-DIST-01 satisfied only when step 6 returns Accepted and step 7 passes on a clean macOS user account.

Universal binary (NFR-PLAT-01 P2): `lipo -create` of x86_64 and arm64 builds. Not in MVP.

---

## 8 Dev environment setup (steps listed, NOT executed)

Current state: `cargo`/`rustc` missing (verified: `which cargo rustc` returned nothing on 2026-12-03). Homebrew at `/opt/homebrew/bin/brew` (verified).

1. Xcode Command Line Tools (linker, `cc`, `clang`): `xcode-select --install`; confirm with `xcode-select -p`.
2. Rust via the official installer, as published on rust-lang.org [V rust-lang.org/tools/install]:
   `curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh`
   Accept defaults (stable toolchain, `aarch64-apple-darwin` host). Then open a new shell and run `rustc --version` and `cargo --version`.
   Alternative (not preferred, [U] Homebrew formula name and version): `brew install rustup` then `rustup-init`.
3. Pin toolchain: `rustup component add rustfmt clippy`; ensure stable >= 1.92 (tao 0.38 MSRV) [V].
4. Install cargo-audit: `cargo install cargo-audit --locked` (0.23.0 [V]). Optional: `cargo-vet` later.
5. Create the repo: `git init` in `the project folder` (done 2026-12-03, branch main, W-13; was not a git repo before), add `.gitignore` (`/target`, `*.dmg`, `.DS_Store`), add `rust-toolchain.toml`, then the workspace skeleton from §7.1.
6. Tools for measurement: `footprint` (ships with macOS, §10), `hyperfine` [U] via Homebrew for cold-start timing, Instruments (Xcode) for frame analysis.
7. Apple Developer account and Developer ID certificate: required for NFR-DIST-01; owner and cost not verified [U].

---

## 9 Spike plan (M0)

The brief listed six spikes. Kept six. If a five-spike plan is wanted, merge S1 and S2.

Exit rule: M0 is done when S1 to S6 all pass or each failure has an accepted fallback recorded in ADR text.

| # | Spike | Procedure | Pass criteria | Fail action |
|---|---|---|---|---|
| S1 | Window + WebView | tao window; `WebViewBuilder::build_as_child`; load `https://example.com` and `cora://chrome/index.html`; resize window; measure cold start | Window and page render; resize relayouts both views without flicker; cold start to first paint <= 1.0 s on M-series (NFR-PERF-01 target); cargo builds on aarch64 with pinned versions | Switch to winit 0.30.x (crates.io shows 0.30.13 [V]) and re-test; if still fails, revisit ADR-001 |
| S2 | Multiple WebViews as tabs | Create 10 content WKWebViews with `build_as_child`; attach/detach, show one at a time; check `set_visible`/bounds APIs [U]; open 3 pages; switch tabs 100 times; record switch latency and RSS; try moving one WebView to a second window | Switch <= 100 ms p95 (NFR-PERF-02); tab state (scroll, form input) preserved; no leaked WebViews after close (RSS returns within 10%); reparent works or FR-TAB-05 "Move to new window" marked partial | If switch > 100 ms, keep 1 live WebView + snapshot placeholders; if leak, fix via explicit `removeFromSuperview` and drop delegate refs |
| S3 | Chrome WebView <-> core IPC | Chrome page sends `Navigate` and `TabActivate` via `window.ipc.postMessage`; core sends `TabsChanged` via `evaluate_script`; animate sidebar 60 fps; open a full-window overlay by resizing chrome WebView; test click on content behind overlay; check `window.ipc` undefined in content WebView; check CSP blocks inline script | Round trip p95 <= 5 ms on main thread; 60 fps in sidebar animation (Instruments); overlay receives clicks and Esc closes; content WebView has no `window.ipc`; CSP violation test fails as expected; origin check rejects non-`cora://` sender | If latency or hit-testing fails, use native sidebar for chrome (ADR-002 fallback B) |
| S4 | Session restore | Open 5 tabs (2 pinned), navigate, scroll, fill a form; kill -9 the process; relaunch; save/restore `session_tabs`; test `interaction_state` restore [U] | Order, pin state, active tab, and URLs restored after kill -9; reload-state within 1 s; no duplicate tabs; DB passes `PRAGMA integrity_check` | If interaction_state unavailable, restore URL only and mark FR-TAB-10 partial |
| S5 | Download delegate | Serve test files (small, large, `Content-Disposition: attachment`, duplicate name) from a local HTTP server; wry download handlers plus `WKDownload` delegate; cancel mid-way; test pause/resume; check quarantine xattr (`xattr -l`) on finished file | Start, progress, complete, cancel work; no overwrite (suffix applied); quarantine attribute present; completed path reported correctly (know macOS empty-path limitation: compute path in our handler) | Pause/resume red: ship without pause, mark FR-DL-01 partial; quarantine missing: set `com.apple.quarantine` ourselves |
| S6 | Find in page and private/data | `findString` on a long page with 20 matches; compute "n of m" by injected script; test `caseSensitive`; open private window, browse, close, then search disk for cookies/cache (`~/Library/WebKit/<bundle-id>` and `~/Library/Caches/<bundle-id>`); test certificate challenge flow on `expired.badssl.com` [U URL] | Find next/prev works; count accurate to within the injected script's definition; private leaves no residue after close; cert error page shows; Advanced proceed works for one host and resets on quit | If count mismatch, show "n matches" without total; if residue, change store creation and retest |

Test environment for all spikes: macOS 14 (minimum) and macOS 26 (current dev machine, 26.7.1). Note: M0 local spikes ran on macOS 26.7.1 (`arm64`); macOS 14 compatibility verification is deferred to CI / M4 pre-release gate (§9.1).

### 9.1 M0 exit resolutions and accepted fallbacks (2026-12-05)

M0 exit rule is satisfied by confirming `ADR-001` (Wry + WKWebView) and `ADR-002` Option A (HTML/CSS chrome) with the following recorded resolutions for partial/failing spike criteria:

- **S1 (cold start `~1.17–1.48 s` vs `1.0 s` target):** Accepted as WebKit first-init baseline for M1 kickoff; revisit startup optimization before M4 `NFR-PERF-01` sign-off.
- **S2 (RSS `<= 10%` vs pre-WebKit baseline):** Superseded by multi-cycle steady-state soak (no sustained growth across 30 create/close cycles); explicit `removeFromSuperview` + delegate drop retained.
- **S3 (real synthetic click/Esc intermittent miss in spike):** Proceed with Option A into M1 real UI; escalate to Fallback B (native sidebar) only if real user interaction in M1 exhibits input/focus loss.
- **S4 (end-to-end `<= 1.0 s` inconsistent; form inputs not restored):** Accepted with lazy/deferred tabs (`FR-TAB-10` restores URL, history, and scroll via SQLite + `interactionState`; form inputs remain un-restored).
- **S5 (no public pause API; Wry crash on resumed downloads):** Accepted (`FR-DL-01` partial: ship cancel + resume-from-data; own `WKDownload` delegate deferred to M3).
- **S6 (cert error UI not wired in spike):** Deferred to M1 (`FR-SEC-05` Go-back interstitial via `cert_error` + custom `WKNavigationDelegate` via `objc2`).
- **macOS 14 coverage:** Deferred to CI (`macos-14` runner) / M4 pre-release testing; daily development runs natively on macOS 26.7.1 (`arm64`) without a VM.

### 9.2 Stage 0 spikes T-006, T-007, T-008 (2026-12-10)

All three are feasible. Each was checked with one WKWebView probe (`spikes/stage0-webkit-probe/run.sh`: Swift, local HTTP page and a self-signed TLS server; it writes nothing to the Keychain), run on macOS 26.7.1 on Apple Silicon. macOS 14 was not run. Nothing was built in Lethe.

| Spike | Question | Result | Feasible | Limits and next step |
|---|---|---|---|---|
| T-006 (B-11) | Can Lethe show memory and CPU per tab? | Three WKWebViews (two on `127.0.0.1`, one on `localhost`) had three different WebContent pids, read from `_webProcessIdentifier`. `proc_pid_rusage(RUSAGE_INFO_V4)` worked on them without extra rights: footprint 25, 18 and 10 MB. A 1.5 s script loop in one tab added 1,524 ms CPU to that pid and 1–2 ms to the others | Yes | `_webProcessIdentifier` is private WebKit API: read it through `respondsToSelector`, and show only the total of all WebContent processes when it is missing. Pages opened with `window.open` may share a process with their opener [I]; mark those rows as shared. A sleeping tab has no process (0 MB). CPU % = CPU time delta over a 2 s sample. Unblocks T-302 together with T-202 |
| T-007 (B-15) | Which certificate details and network checks can Lethe read? | The failed navigation (`NSURLErrorDomain` −1202) carried the peer `SecTrust` under `NSURLErrorFailingURLPeerTrustErrorKey`. `SecTrustEvaluateWithError` returned −67843 ("certificate is not trusted"); the chain gave subject, issuer and expiry. `NWPathMonitor` gave status `satisfied` and interface type Wi-Fi; `CFNetworkCopySystemProxySettings` gave the proxy flags; `getaddrinfo` resolved `localhost` and failed `nonexistent.invalid` (EAI_NONAME) | Yes | Map reason codes to rows: −67843 not trusted, −67818 expired, −67602 host name mismatch (messages read with `SecCopyErrorMessageString`; only −67843 was produced by a real page). The challenge handler in `navigation.rs` already holds the same `SecTrust` for Proceed. No Wi-Fi network name (needs Location access); show "Wi-Fi connected" instead. Checks run only on click (NFR-SEC-02). Unblocks T-103 and T-403 |
| T-008 (B-14) | Can Lethe offer to save a password and fill it without exposing a bridge to the page? | A message handler added in a named `WKContentWorld` ("lethe-pw") was invisible to the page (`typeof window.webkit.messageHandlers.lethePw` was `undefined` in the page world). A submit listener in that world posted host, username and password length to the app; a script run in that world filled the fields, and the page read the filled value | Yes | Lethe must add the handler and script to the content view's `WKUserContentController` through `WebViewExtMacOS` (wry does not expose content worlds). Store logins as Keychain internet-password items; ask before saving (Never, Not now, Save); confirm identity with LocalAuthentication before reveal or fill. With ad-hoc builds macOS is expected to ask for Keychain access again after each rebuild, because the item's access list names the code signature [I]; Developer ID signing ends that. The system Passwords app's autofill is not offered to a WKWebView app for arbitrary sites [I], so Lethe keeps its own store. Unblocks T-404 together with T-307 |

---

## 10 Performance and memory measurement (NFR-PERF)

Principles: measure on a release build, on Apple Silicon, with the machine plugged in, Low Power Mode off, no other heavy apps, five runs, report median and p95.

### 10.1 NFR-PERF-01: cold and warm start
- Cold: before each run, quit Lethe and run `sudo purge` (clears file cache) [I]. Start `lethe-app` with env `LETHE_BENCH=1`; the app logs monotonic timestamps: process start (`main` entry), window created, chrome `ready` IPC received, first paint callback. Cold start = main entry to chrome ready. Pass: <= 1.0 s.
- Warm: second and third launch without purge. Pass: <= 0.5 s.
- Cross-check with external timing: `hyperfine` [U] on `open -W Lethe.app` is coarse; use it only as sanity check.
- Frame-accurate check (optional): screen recording at 120 fps; count frames from launch click to window content visible.

### 10.2 NFR-PERF-02: interaction latency and animation
- Tab switch: timestamp at IPC receive of `TabActivate` on main thread to `evaluate_script` ack of `TabsChanged`, plus visual present time from screen recording. Pass: p95 <= 100 ms.
- Palette open: same method for `Palette` open event. Pass: <= 100 ms. The first drawing cost 68-217 ms, so the sidebar draws the palette once, unseen, 400 ms after start-up (about 40 ms afterwards).
- Sidebar animation: Instruments "Animation Hitches" template or a `requestAnimationFrame` delta logger in chrome (`dt` > 20 ms counts as a dropped frame). Pass: no dropped frames in a 2 s collapse/expand at 60 Hz.

### 10.3 NFR-PERF-03: shell idle RAM with one tab (excluding page content)
Definition: sum of physical footprint of:
- Lethe main process,
- the WebContent process hosting the chrome WebView (identify by `pid` from WebKit; or by comparing `footprint` before and after chrome creation [U]),
- the WebKit Networking process if it is only used by chrome,
excluding processes that host content tabs.

Method:
1. Launch Lethe with one tab showing `about:blank` (no page content).
2. Wait 10 s for idle.
3. `footprint -p <pid>` for each process; record "phys_footprint". Repeat for 5 runs.
4. Report median in MB. Pass threshold: <= 250 MB once the M1 baseline is recorded (PRD says target set after M1 baseline). Record baseline in the progress tracker.

Notes: `ps -o rss` overcounts shared framework pages; prefer `footprint`. Compare against an empty WKWebView harness (S1 binary) to isolate Lethe's own cost.

### 10.4 Memory under multi-tab load (informational for FR-TAB-12)
- Open 10 content tabs of fixed test pages (local server, no network variance); record total footprint of all WebKit processes and Lethe. Use results to decide whether FR-TAB-12 discard moves to P1.

### 10.5 Reporting
- Each measurement appends a row to `06-PROGRESS-TRACKER.md` (date, build commit, macOS version, value, pass/fail). Raw outputs stored under `docs/perf/` (to be created in M1) [I].

---

## 11 Risks

| ID | Risk | Likelihood | Impact | Mitigation | Owner spike |
|---|---|---|---|---|---|
| T-R1 | WKWebView lacks APIs needed for PRD (favicon, audio state, cert chain, download pause, find count) | High | Medium | Workarounds in §2.1.1; flag partial in tracker; accept gaps for MVP | S5, S6 |
| T-R2 | Overlay hit-testing and layering between two WKWebViews misbehaves | Medium | High | Resize-based overlay (§2.2.1); fallback native sidebar (ADR-002) | S3 |
| T-R3 | IPC or animation misses NFR-PERF-02 | Medium | Medium | Keep payloads small; CSS transforms; measure before M2 | S3 |
| T-R4 | wry/tao pre-1.0 breaking changes | High | Medium | Pin versions; read changelog before bump; keep wry calls in one crate | S1 |
| T-R5 | Need for `unsafe` exceeds NFR-SEC-01 comfort | Medium | Medium | Confine to `lethe-platform-macos`; SAFETY notes; review in each PR | S1, S5 |
| T-R6 | Multi-WebView memory cost pushes NFR-PERF-03 over 250 MB | Medium | High | Measure after M1; discard inactive tabs (FR-TAB-12 to P1); remove unneeded handlers | S2 |
| T-R7 | Private window leaves disk residue | Low | High | nonPersistent store; S6 residue test; document download exception | S6 |
| T-R8 | CEF path rejected but Servo/CEF needed later | Low | High | Keep wry calls in one crate; no shared abstraction until needed | ADR-001 review |
| T-R9 | macOS major update changes WebKit behavior | Medium | Medium | Test on 14 and 26 (§9); CI on latest runner | S1, S3 |
| T-R10 | Supply-chain compromise via crate | Low | High | Committed lockfile; cargo audit; cargo-vet at P2; minimal deps | §5.9 |
| T-R11 | Notarization or Developer ID not available | Low | High | Check Apple Developer account before M4; Apple account status unverified [U] | Packaging |
| T-R12 | Rust toolchain not installed (A4) delays M0 | Certain until installed | Medium | Step 8.2; M0 starts after rustc present | Setup |
| T-R13 | Solo capacity; dates unknown until M0 (R4) | High | High | Milestone dates set after S1 to S6; cut P1 items first | PM |
| T-R14 | Design scope creep (split view, PiP) (R3) | High | Medium | AI panel dropped (A5 closed); split view and PiP stay P1 with cut line in tracker | PM |
| T-R15 | Chrome UI in HTML is less native for a11y | Medium | Medium | VoiceOver test in M2; ARIA review; keyboard test script | M2 |
| T-R16 | Per-tab memory/CPU not reachable on WKWebView | Low (T-006 done 2026-12-10: reachable through a private property) | High | Fallback to the total when `_webProcessIdentifier` is missing; check on each macOS update | M5 |
| T-R17 | Tab sleep loses form input | High | High | Skip edited tabs; test | M5 |
| T-R18 | Personal data or secrets published with the repository | Medium | High | Review before going public | M5 |

---

## Appendix A Sources (accessed 2026-12-03)

| Topic | Source |
|---|---|
| wry version list, build_as_child, WebViewBuilder handlers, macOS download notes | https://docs.rs/crate/wry/latest ; https://lib.rs/crates/wry ; https://docs.rs/wry/latest/wry/struct.WebViewBuilder.html ; https://github.com/tauri-apps/wry/blob/dev/CHANGELOG.md |
| wry NewWindowResponse, macOS configuration hooks | https://docs.rs/wry/latest/src/wry/lib.rs.html |
| tao 0.38.0, MSRV 1.92, objc2-app-kit 0.3.2 requirement | https://crates.io/crates/tao ; https://v2.tauri.app/release/tao/ |
| winit 0.30.13 | https://crates.io/crates/winit |
| objc2 0.6.5 (Oct 5 2026), objc2-web-kit | https://lib.rs/crates/objc2 ; https://docs.rs/objc2-web-kit/latest/objc2_web_kit/struct.WKWebView.html |
| rusqlite 0.43.0, bundled SQLite 3.54.1 | https://crates.io/crates/rusqlite ; https://github.com/rusqlite/rusqlite/releases |
| tokio, serde, tracing (existence and version context; tracing 0.1.44 from badge) | https://crates.io/crates/tokio ; https://crates.io/crates/serde ; https://crates.io/crates/tracing |
| cargo-audit 0.23.0 | https://crates.io/crates/cargo-audit |
| WKNavigationDelegate download policy (macOS 11.3+) | https://github.com/WebKit/WebKit/blob/main/Source/WebKit/UIProcess/API/Cocoa/WKNavigationDelegate.h ; https://developer.apple.com/documentation/webkit/wknavigationdelegate/webview(_:navigationaction:didbecome:) |
| WKWebsiteDataStore nonPersistent, data stores | https://developer.apple.com/documentation/webkit/wkwebsitedatastore |
| WKContentRuleList, WKContentRuleListStore, WKUserContentController | https://developer.apple.com/documentation/webkit/wkcontentrulelist ; https://developer.apple.com/documentation/webkit/wkcontentruleliststore ; https://developer.apple.com/documentation/webkit/wkusercontentcontroller |
| WKWebView find (macOS 11.0+), WKFindConfiguration, WKFindResult | https://developer.apple.com/documentation/webkit/wkwebview/findstring:withconfiguration:completionhandler:?language=objc ; https://codeworkshop.net/objc-diff/sdkdiffs/macos/11.0/WebKit.html |
| WKWebView print, PiP (page API) | https://github.com/WebKit/WebKit/blob/main/Source/WebKit/UIProcess/API/Cocoa/WKWebView.h ; https://developer.apple.com/documentation/webkitjs/adding_picture_in_picture_to_your_safari_media_controls |
| WWDC22 if-frame-url content blocking | https://developer.apple.com/videos/play/wwdc2022/10049?time=146 |
| Servo 0.1.0 on crates.io | https://servo.org/blog/2026/04/13/servo-0.1.0-release/ |
| CEF crate version; CEF app requirements (helpers, entitlements, ~1 GB download) | https://lib.rs/crates/cef ; https://v3.tauri.app/develop/cef ; https://github.com/tauri-apps/cef-rs |
| CEF macOS allocator crash issue | https://github.com/chromiumembedded/cef/issues/4260 |
| Rust install command | https://rust-lang.org/tools/install/ |
| Supply-chain context | https://thehackernews.com/2026/08/rust-supply-chain-attack-puts-build.html ; https://safeguard.sh/resources/blog/rust-malware-today |

## Appendix B Open items (unverified, to resolve in spikes or before M1)

| Item | Where | Status |
|---|---|---|
| Exact wry API for custom protocol, `set_visible`, `set_bounds`, `with_transparent`, `with_incognito`/non-persistent option | S1, S2, S3, S6 | [U] |
| Multiple `build_as_child` WebViews in one window used as tabs | S2 | [U] |
| WKDownload pause/resume and resume data | S5 | [U] |
| Current-page certificate chain, challenge-based proceed | S6 | [U] |
| Audio-playing and mute state from WKWebView | M2 | [U] |
| Web notifications support | FR-SEC-02 decision | [U] |
| Favicon retrieval method | M1 | [U] |
| WKWebView PiP on macOS | S2 / M4 | [U] |
| Quarantine attribute set by WKDownload | S5 | [U] |
| Latest versions of winit, serde, tokio, toml, url, directories | M0 | [U] (versions not captured) |
| GitHub Actions macOS arm64 runner name and availability | CI (M0) | [U] |
| Homebrew rustup formula name and behavior | §8 | [U] |
| Apple Developer account status | NFR-DIST-01 | [U] |
| `NSWorkspace.setDefaultApplication` availability and name | FR-SET-02 | [U] |
| `muda` crate suitability for menu bar | FR-MENU-05 | [U] |

## Appendix C Checks performed on this document

- PRD file read: `docs/02-PRD.md` (163 lines). Exists.
- PRD ID count: 65 FR bullets and 10 NFR bullets. This document maps all 75 (§6).
- Only PRD IDs are cited. Verified by grep (see report).
- Update 2026-12-08: 12 FR and 2 NFR added (PRD now has 80 FR and 12 NFR); §6 and §6.2 rows added. Counts above describe the 2026-12-03 version.
- No files other than this one were created or modified. No install, no cargo, no rustup executed.
