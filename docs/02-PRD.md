# Lethe Browser — Product Requirements Document (PRD)

> **Naming:** the product is **Lethe**: `lethe-*` crates, `lethe://`, `Lethe.app` and `LETHE_*`. The profile lives in `Lethe/` (database `lethe.db`); support for profiles, schemes and variables of the former name was removed on 2026-12-09. The bundle identifier is `app.lethebrowser.Lethe`. The Figma variable collection keeps its original name.

Version: 1.0.0 | Date: 2026-12-09 | Owner: Kay | Status: Draft for approval
Related: 01-BRD.md, 03-TECH-ARCHITECTURE.md, 04-TEST-PLAN-FUNCTIONAL.md, 05-TEST-PLAN-UIUX.md, 06-PROGRESS-TRACKER.md
Design source of truth: Figma file `o58WEkUowypEyP3zud1UU5`, page `lethe` (sections `UI · Core`, `UI · Panels`, `UI · Advanced`, `UI · Settings`, `UI · v1.0.0 Tambahan`; variable collection `Cora`).

## 1. Product summary
Lethe is an open-source, minimal, dark-only web browser for developers who keep many tabs open and want the browser to stay light. Version 1.0.0 targets macOS (Rust, Wry on WKWebView); Windows and Linux are planned later. The vertical sidebar (Dia/Arc style) holds the address bar, pinned tabs and tab list. Main brand message: not decided (01-BRD.md OD-13).

## 2. Goals / non-goals
Goals
- G1 Daily-driver browsing on macOS with fast, quiet UI.
- G2 Vertical sidebar as the single navigation surface for pinned tabs and tabs; the address bar and navigation buttons sit in the header above the page.
- G3 Consistent design system: dark only, neutral grey, near-white accent `#F4F4F5`, SF Pro Rounded only (matches the logo wordmark), Lucide icons.
- G4 Privacy by default (tracker blocking, HTTPS-first, no usage telemetry; crash reports only if the user turns them on).
- G5 Stays light with many tabs open (tab sleep, archive, task manager). Brand message: "Stays light, however many tabs you open." (01 OD-13).
- G6 Open source, free for everyone to use and contribute to.
Non-goals (MVP)
- Windows/Linux builds (planned after 1.0.0), mobile, extensions ecosystem, sync accounts, Spaces and tab folders (bookmark folders in the sidebar are in, FR-BKM-04), light theme, custom accent colors, AI assistant/features.

## 3. Target users
- U1 PRIMARY (Kay, 2026-12-08): developer on Mac who keeps many tabs open, runs local dev servers, and wants the browser to stay light.
- U2 Anyone who wants a quiet, open-source, vertical-tab browser.

## 4. Assumptions and open decisions
- A1 Engine: Rust + Wry (WKWebView) for the MVP. CONFIRMED (ADR-001, tracker B-02). CEF and Servo were considered.
- A2 Chrome UI (sidebar, overlays): HTML/CSS in a WebView layer. CONFIRMED (ADR-002, tracker B-02).
- A3 macOS 14+ on Apple Silicon is the minimum target. CONFIRMED by Kay 2026-12-03 (recommendation accepted).
- A4 CLOSED (2026-12-04): Rust toolchain installed (tracker B-01).
- A5 CLOSED (Kay, 2026-12-03): AI assistant panel dropped. No AI features in product. FR-ADV-02 kept as DROPPED for ID traceability.
- A6 Brand is Lethe. `Lethe-brand-assets/` supersedes Figma `Brand/*` for logos. App assets follow §13.5 (NFR-DIST-02, tracker B-10).
- A7 Open source (Kay, 2026-12-08). License MPL-2.0 (Kay, 2026-12-10, 01 OD-11).
- A8 macOS first; Windows and Linux later (Kay, 2026-12-08).

## 5. Priorities and milestones
P0 = MVP must-have, P1 = MVP should-have, P2 = post-MVP.
- M0 Foundation: toolchain, repo, window + WebView, CI.
- M1 Core browsing: FR-NAV, FR-TAB (basic), FR-FIND, FR-ERR.
- M2 Sidebar complete: pinned, context menu, collapsed/peek, FR-CMD, new tab page.
- M3 Data + privacy: FR-HIS, FR-BKM, FR-DL, FR-SEC, session restore, FR-SET.
- M4 Polish + release: FR-ONB, private window, split view, tab overview, PiP, a11y, packaging/signing.
- M5 Version 1.0.0 scope update: tab lifecycle, performance settings, new states and screens, rename to Lethe, open-source readiness.

Priorities of the requirements added on 2026-12-08 are proposals until Kay confirms them.

## 6. Functional requirements
Format: ID | Requirement | Priority | Figma frame.

### 6.1 Navigation and address bar (FR-NAV)
- FR-NAV-01 | Enter URL or search text in address bar; Enter navigates; invalid URL falls back to default search engine | P0 | Main / Sidebar Open
- FR-NAV-02 | Back, Forward, Reload (Stop while loading) controls with correct enabled/disabled state | P0 | Main / Sidebar Open
- FR-NAV-03 | Address bar shows lock icon for HTTPS, warning for HTTP/invalid cert; click opens site info (FR-SEC-01) | P0 | Main / Sidebar Open
- FR-NAV-04 | Cmd+L focuses address bar and selects all; Esc restores URL | P0 | Overlay / Command Palette
- FR-NAV-05 | Inline autocomplete from history/bookmarks/open tabs | P1 | Overlay / Command Palette
- FR-NAV-06 | Loading indicator for the active tab; title and favicon update after load. The icon is kept with the session, so a restored tab shows it before it loads; none is kept for private windows and start-up uses no network for it | P0 | Sidebar / Tab States
- FR-NAV-07 | HTTPS-first: try https before http when scheme omitted; interstitial before http-only load | P1 | Error · Insecure connection. Built 2026-12-10: a host typed without a scheme is tried over HTTPS and, if the connection or certificate fails, the warning (or certificate) page is shown; an address typed with http:// warns at once; a clicked http link is tried over HTTPS first; an https page that redirects to http warns. No warning for local addresses: loopback, private, link-local and carrier-grade NAT addresses, single-label names, and names ending in .localhost, .test, .local or .internal. "Continue to site" lasts per host until Lethe quits; private windows keep their own list
- FR-NAV-08 | Pointing at a link shows its address in a small label at the bottom right of that page; it moves to the bottom left while the pointer is where it would be, long addresses are cut in the middle, and it takes no clicks (2026-12-11, U-08) | P2 | Adjust / U-08
- FR-NAV-09 | Address bar in the header above the page, always (Kay 10 Dec; Figma `Main / Address Bar on Top`): back, forward, reload/stop, security icon, full URL, bookmark, downloads, share and page actions sit in the first row of the content card; the sidebar has no address bar or navigation row. With the sidebar hidden the same row, with the sidebar toggle first, stays the first row of the card (8 px from every window edge). Popovers hang 4 px under the row, aligned with their control: Site info and the permission prompt under the lock icon; Add bookmark, Downloads, Share and Page actions under their buttons (Downloads opened from the sidebar footer stays at the bottom left). Dialogs without a toolbar control stay centred. History, Bookmarks, Archived tabs, Task manager, Passwords and Tab overview fill only the area under the row; the first five show `lethe://history`, `lethe://bookmarks`, `lethe://archived`, `lethe://tasks` and `lethe://passwords` with the Lethe mark in place of the lock (Back returns to the page, Reload refreshes the Lethe page; bookmark, share and page actions are off). A new tab shows an empty field with a search icon and "Search or enter address". Error pages show the failed address with the warning icon. Split view has one row, for the focused pane, and the focused pane has a 1 px accent outline | P1 | Main / Address Bar on Top

### 6.2 Tabs and sidebar (FR-TAB)
- FR-TAB-01 | Open new tab (Cmd+T), close tab (Cmd+W), reopen closed tab (Cmd+Shift+T) | P0 | Main / Sidebar Open
- FR-TAB-02 | Vertical tab list in sidebar; click to switch; active tab visually distinct (contrast AA) | P0 | Sidebar / Tab States
- FR-TAB-03 | Pinned tabs grid (one level) above tab list; pin/unpin from context menu or drag. Closing a pinned tab (Cmd+W, Close) keeps the pin: the page is unloaded, the tile dims and the click loads its address again; only Unpin or "Close and unpin" removes it. Closing another tab never loads a closed pin | P0 | Sidebar / Tab States
- FR-TAB-04 | Tab states: loading spinner, audio playing, muted, hover with close button, unread dot on pinned | P1 | Sidebar / Tab States. Built 2026-12-10: the audio icon follows every awake tab, not only the visible one
- FR-TAB-05 | Tab context menu: Pin/Unpin, Duplicate, Mute/Unmute, Copy link, Move to new window, Close, Close others, Close below | P1 | Sidebar / Tab States. Built 2026-12-10: Mute covers the whole page, including media that starts later. A pinned tab has "Close and unpin" instead of Close others and Close below
- FR-TAB-06 | Drag to reorder tabs; drag between pinned and normal area | P1 | Main / Sidebar Open
- FR-TAB-07 | Cmd+1..9 jump to tab; Cmd+Shift+[ / ] prev/next | P1 | Settings / Shortcuts
- FR-TAB-08 | Sidebar collapse/expand (Cmd+S or toggle button; Save page is Cmd+Shift+S); collapsed keeps the toolbar row as the first row of the content card (FR-NAV-09); hover left edge peeks sidebar as overlay | P0 | Main / Sidebar Collapsed + Peek
- FR-TAB-09 | Sidebar width fixed 260px (resizable 220-360 in P2); persisted | P1 | Settings / Appearance
- FR-TAB-10 | Session restore: reopen last tabs, pinned tabs, order, active tab after quit/crash | P0 | Settings / General
- FR-TAB-11 | Tab overview grid with search (Cmd+Shift+A) | P1 | Tab overview
- FR-TAB-12 | Tab discard of inactive tabs under memory pressure (setting, on by default; separate from timed sleep). Checked every 30 s. At the macOS warning level one tab idle at least 10 minutes, at most one every 2 minutes; at critical up to three tabs idle at least 60 s per check. Least recently used first, and never the tab just left; same exceptions as FR-TAB-13/14 | P2 | n/a
- FR-TAB-13 | Time-based tab sleep: discard inactive tabs after a set time (default 30 min, can be turned off); reload on activation. Never sleep the active tab, tabs playing audio or in a call, or tabs with edited form fields. At most four background tabs stay awake: beyond the four most recently used, a tab sleeps after 5 minutes instead of the full delay (same exceptions, per window). A sleeping tab is marked in the sidebar: its icon stays, dimmed (else the icon of another open tab on the same site, else the site's first letter), "asleep" in its label, tooltip "Sleeping · Click to wake" | P0 | Settings / Performance
- FR-TAB-14 | Sleep exceptions: localhost tabs stay awake by default; user-managed "Never sleep these sites" list | P0 | Settings / Performance
- FR-TAB-15 | Task manager (Shift+Esc, proposed): memory and CPU per tab, Sleep per tab, Wake all. Feasibility on WKWebView unverified (03 ADR-005) | P1 | Task manager. Built 2026-12-10 (T-302): current window only; memory is that of the page processes
- FR-TAB-16 | Archived tabs: tabs unused for 7 days leave the sidebar and are listed with search, Restore and an empty state (Shift+Cmd+E, proposed); never deleted automatically | P1 | Archived tabs
- FR-TAB-17 | Confirm before closing multiple tabs, with "Don't ask again" | P2 | Dialog / Close multiple tabs

### 6.3 Command palette (FR-CMD)
- FR-CMD-01 | Cmd+K opens palette over scrim (Cmd+T opens a new tab, then focuses the palette in new-tab mode); Esc closes | P0 | Overlay / Command Palette
- FR-CMD-02 | Result groups: Search, Open tabs, History, Bookmarks, Commands, ranked, keyboard navigable (Up/Down/Enter/Cmd+Enter) | P0 | Overlay / Command Palette
- FR-CMD-03 | Commands: toggle sidebar, open settings, clear data, toggle private window, etc. with shortcut hints | P1 | Overlay / Command Palette
- FR-CMD-04 | Enter on tab result switches to the tab instead of opening a duplicate | P1 | Overlay / Command Palette

### 6.4 Find in page (FR-FIND)
- FR-FIND-01 | Cmd+F opens find bar; incremental match highlight; count "n of m"; Enter/Shift+Enter next/prev; Esc closes | P0 | Overlay / Find in Page
- FR-FIND-02 | Case-sensitive toggle | P2 | Overlay / Find in Page

### 6.5 Downloads (FR-DL)
- FR-DL-01 | Downloads start from links; progress, pause/resume/cancel; default folder ~/Downloads | P0 | Downloads. Built 2026-12-10: Pause keeps the partial file; when the server cannot resume, the item says it will restart. Cancel deletes the partial file. At quit, running downloads are paused
- FR-DL-02 | Downloads popover: active (progress bar), completed, failed with Retry; Show in Finder; Clear | P0 | Downloads. Built 2026-12-10: progress is real (updated about 4 times a second); a failed resume shows Retry
- FR-DL-03 | Filename collisions get numeric suffix; no overwrite | P0 | Downloads
- FR-DL-04 | Warn before opening executables; quarantine attribute set | P1 | Downloads

### 6.6 History (FR-HIS)
- FR-HIS-01 | Record visited pages (title, URL, time) except private window | P0 | History
- FR-HIS-02 | History page: search, ranges, group by Today/Yesterday/date, remove one entry or several chosen ones, open an entry in a new tab | P0 | History
- FR-HIS-03 | Browsing data page (`lethe://data`): cache and cookie/site data totals; clear by range (last hour, 24 hours, 7 days, all time) and types (history, cookies and site data, cache, saved passwords) after a question; the sites that keep data with the kinds they keep, removed one at a time or all together; see section 13 | P0 | Adjust / U-15 · Browsing data
- FR-HIS-04 | Cmd+Y opens history | P2 | History

### 6.7 Bookmarks (FR-BKM)
- FR-BKM-01 | Add bookmark (Cmd+D) popover with name and folder (nested folders shown indented, the one used last preselected); Save/Cancel/Remove | P0 | Add bookmark
- FR-BKM-02 | Bookmarks page: folder list with counts, indented as folders nest, rows, search, edit/delete; opened from the Bookmarks button at the bottom of the sidebar, Option+Cmd+B, or the Bookmarks menu | P1 | Bookmarks
- FR-BKM-03 | Import bookmarks/history during onboarding or from the Bookmarks page, from Chrome, Dia, Brave, Edge, Arc (every profile), Safari, or a bookmarks HTML file. Only browsers with data on this Mac are listed. Folders keep their nesting at any depth; the bookmarks bar is the top level. Bookmarks already saved keep their folder and title, unless "Restore folder structure from" is chosen: then they move into the source's folders and folders left empty are removed. History is a separate checkbox, off by default: last 90 days, at most 10,000 addresses | P2 | Onboarding / 2 Import
- FR-BKM-04 | Bookmark tree in the sidebar, under the pinned tabs: a collapsible "Bookmarks" section, at most 40% of the window with its own scroll; the section and open folders are remembered. A click goes to the tab already on that address or opens one, Cmd+click opens it in the background. Right-click creates, renames and deletes folders (with the item count) and bookmarks; drag reorders and moves them, never a folder into its own subfolder; a tab dragged onto a folder is bookmarked there | P1 | Main / Address Bar on Top
- FR-BKM-05 | Import by profile. For a Chromium browser with more than one profile, "Import from…" asks where to put it: this profile (default), or separate profiles, one per browser profile, each listed with its bookmark count and whether the Lethe profile is new or already there. A profile of the same name (any case) is merged into, never duplicated; one without bookmarks is brought only with history; the 16 profile limit holds. History goes into the matching profile only. Running it again adds only what is missing; nothing is overwritten or removed, and Lethe does not switch profile by itself. "Remove empty folders…" on the Bookmarks page deletes folders holding no bookmark, after asking. Not part of it: passwords (they come from an exported CSV file instead: Settings > Import, Settings > Passwords and onboarding, U-25), cookies, open tabs, extensions, and the choice during onboarding | P2 | Dialog / Import from browser

### 6.8 Site info, permissions, security (FR-SEC)
- FR-SEC-01 | Site info popover: connection secure/not, certificate details (issued to and how many more names, issued by, valid from, valid until, SHA-256 fingerprint on request with Copy), cookies count, site settings link | P0 | Site info
- FR-SEC-02 | Per-site permissions (camera, microphone, location): ask/allow/block, persisted, revocable | P1 | Site info. Built 2026-12-10: every new site asks; Allow and Block are remembered, so a site is asked once. macOS must also allow Lethe in System Settings. An embedded site is remembered for the page it sits in. Private windows honour saved Block, ignore saved Allow and forget their own answers when the last private window closes. Location works in the main page of secure sites only. Notifications are not available in 1.0.0: WebKit gives apps no supported way to grant them
- FR-SEC-03 | Permission request prompt with Allow/Block/Dismiss | P1 | Permission prompt. Changed 2026-12-10: no device list (the Mac's default camera and microphone are used) and no "Remember" box; Dismiss refuses once without saving. Camera and microphone asked together share one prompt
- FR-SEC-04 | Tracker/ad-content blocking default on, per-site toggle | P1 | Settings / Privacy & Security
- FR-SEC-05 | Certificate error interstitial: Go back (primary), Advanced (ghost); layout in section 13.3 | P0 | Error · Insecure connection
- FR-SEC-06 | Private window: no history/cookie persistence, distinct banner, closes wipes data | P1 | Private window. Built 2026-12-10: downloads from a private window are listed only in private windows, marked Private and never written down; zoom chosen there is not saved; closing the last private window asks before cancelling running downloads. The downloaded files stay in the folder
- FR-SEC-07 | Password manager with a platform-neutral interface: offer to save, autofill after confirming identity, Passwords page with search, add, edit, delete, copy and reveal. Secrets live in the operating system's secure storage, never in Lethe files or logs | P2 | Passwords; Dialog / Save, Autofill, Edit password. Built 2026-12-10 (T-404): HTTPS sites and local HTTP only; "Offer to save passwords" switch in Privacy & Security (on by default); no save offer in a private window; "Never" sites are listed on the Passwords page and can be removed; one set per profile, removed with the profile; main frame only
- FR-SEC-08 | Optional crash reports: off by default, switch in onboarding and Privacy & Security; no page addresses, form data or credentials; sent by email: Lethe opens a mail draft with the report attached and the user sends it (01 OD-17) | P1 | Onboarding / 4 Privacy. Built 2026-12-10 (T-308): the project email address is not set yet, so the draft opens without a recipient

### 6.9 Menus, sharing, notifications (FR-MENU)
- FR-MENU-01 | Page actions (...) menu with items and shortcuts (zoom, print, save, view source, etc.) | P1 | Page actions
- FR-MENU-02 | Share menu: Copy link, Copy as Markdown link, AirDrop, Mail, Messages, Print, QR code | P1 | Share menu
- FR-MENU-03 | Toasts (success, info, warning, error) and update banner. Toasts sit at the bottom right of the window above the page, at most three; success and info leave after 5 seconds, warning and error wait to be closed. The banner is a card above the sidebar tools, or a strip under the toolbar when the sidebar is hidden; closing it hides it until the next release. With the opt-in on, one check runs at launch, at most once a day | P1 | Toasts
- FR-MENU-04 | Page zoom (Cmd +/-/0) persisted per site; sites without their own zoom use the default zoom from Settings > Sites, and Cmd+0 goes back to it (U-27) | P1 | Page actions
- FR-MENU-05 | Native macOS menu bar with all shortcuts | P0 | n/a
- FR-MENU-06 | Native macOS window controls, title-bar interactions and window shortcuts; see section 13.4 | P0 | Main / Sidebar Open, Main / Sidebar Collapsed + Peek, Main / Address Bar on Top, Settings

### 6.10 Settings (FR-SET)
- FR-SET-01 | Settings window with a search box and nav: General, Appearance, Sidebar & Tabs, Search, Privacy & Security, Sites, Passwords, Profiles, Import, Downloads, Extensions (Soon), Performance (FR-SET-09), Shortcuts, About (order from U-27) | P0 | Settings / *
- FR-SET-02 | General: default browser (macOS asks the person to confirm; Lethe opens http and https links and HTML files handed over by macOS), startup behavior, home page (a web address; anything else keeps the old one), open links in (new or current tab, for links from other apps; links in pages that ask for a new window always get a new tab), spell checking. Display language and translate are not part of 1.0.0 (2026-12-10) | P0 | Settings / General
- FR-SET-03 | Appearance: dark-only note and density; no accent control. Sidebar width and position settings were removed from scope (2026-12-10): the sidebar is 260 px on the left by design, so the one layout in Figma and in the app stays the same | P1 | Settings / Appearance
- FR-SET-04 | Search: default engine list (add custom); default engine is Google. Lethe sends no search suggestions requests in 1.0.0, so there is no toggle (2026-12-10) | P0 | Settings / Search
- FR-SET-05 | Sidebar and Tabs: auto-hide; a link to another site clicked in a pinned tab opens a new tab (switch, on by default); closing the active tab selects the tab below or above | P1 | Settings / Sidebar & Tabs
- FR-SET-06 | Shortcuts: view list of shortcuts (P1); remap (P2) | P1 | Settings / Shortcuts
- FR-SET-07 | About: logo, version, architecture (Rust, Wry, WebKit WKWebView, HTML/CSS interface), check for update | P1 | Settings / About. Built 2026-12-10: with "Manual update checks" on, the button asks the latest release of the project repository and offers its page; nothing is downloaded or installed. The repository is set when the app is built (`LETHE_RELEASE_REPO`) and is not chosen yet, so current builds say that update checks are not available
- FR-SET-08 | Settings persisted in a local file; schema versioned | P0 | n/a
- FR-SET-09 | Performance section: sleep on/off, delay, exceptions, localhost, memory on tab hover, open task manager | P0 | Settings / Performance. Built 2026-12-09: sleep on/off, delay (5 minutes to 4 hours, stored 1 to 1440), Never sleep list, localhost. Memory on tab hover (on by default) and Open task manager built 2026-12-10 (T-302)
- FR-SET-10 | Profiles: separate cookies, history, passwords and tabs; create, switch, delete with confirmation. Switching is also possible outside Settings: a profile chip (avatar and name) in the sidebar footer opens a switcher with the profile list, New profile and Manage profiles (opens Settings > Profiles), and the same list sits in a Profiles menu in the macOS menu bar | P1 | Settings / Profiles; Main / Profile Chip; Overlay / Profile Switcher; Menu bar / Profiles
- FR-SET-11 | Downloads settings: folder, ask each time, notification, list cleanup (30 days), warn on risky files | P1 | Settings / Downloads
- FR-SET-12 | Export bookmarks (HTML) and settings; import from a backup file | P2 | Settings / Profiles
- FR-SET-13 | About shows Source code, Report a bug, Contribute, supported platforms, the privacy policy and the open source licenses; links open only on click, the two texts open in place | P1 | Settings / About. Built 2026-12-10 (T-304); the links point to github.com/iarakha/cora
- FR-SET-14 | Appearance: Show full URL (default on). The address bar position setting was removed (the bar is always in the header); an old `address_bar_position = "sidebar"` is read as top | P1 | Settings / Appearance

### 6.11 Onboarding (FR-ONB)
- FR-ONB-01 | First-run flow: Welcome, Import, Choose search engine + set default browser, Privacy (crash reports, off by default); skippable | P1 | Onboarding / 1-4
- FR-ONB-02 | Import shows progress, success and failure states; failure offers Try again or Skip; the source browser is never modified | P1 | Onboarding / Import progress, done, failed. Built 2026-12-10 (T-305): bookmarks only; no Cancel during import

### 6.12 Advanced (FR-ADV)
- FR-ADV-01 | Split view: two pages side by side, draggable divider (each pane at least 320 pt; double click for equal panes; View menu items for the keyboard), clicking a pane focuses it, focus ring on active pane; a message when the window is too narrow | P1 | Split view
- FR-ADV-02 | DROPPED (Kay, 2026-12-03): no AI features. Former scope: AI assistant side panel (summary chip, chat, attach) | P2 (dropped, see A5) | n/a (Figma frame to be removed, DD-09)
- FR-ADV-03 | Picture-in-picture for video | P1 | Picture in picture
- FR-ADV-04 | New tab page: clock, greeting, search field, 6 favorite tiles (editable) | P1 | New Tab page

### 6.13 Error pages (FR-ERR)
- FR-ERR-01 | No internet page with Retry; layout in section 13.3 | P0 | Error · No internet
- FR-ERR-02 | Unreachable host page with Retry, Go back and Search instead; a server's own 404 page is shown as the server sent it (01 OD-15); see section 13 | P0 | Error · Site can’t be reached
- FR-ERR-03 | Crashed-tab page with Reload; layout in section 13.3 | P1 | Figma `Error · Tab crashed`
- FR-ERR-04 | Network diagnosis from the No internet page: shows checks and "Run again"; layout in section 13.3 | P2 | Error · No internet · Diagnose

## 7. Non-functional requirements
- NFR-PERF-01 Cold start to interactive window <= 1.0 s on Apple Silicon (M-series), warm <= 0.5 s.
- NFR-PERF-02 UI interaction (tab switch, palette open) <= 100 ms; 60 fps sidebar animation.
- NFR-PERF-03 Browser shell idle RAM <= 250 MB with 1 tab (measured, excluding page content); target set after M1 baseline.
- NFR-SEC-01 No unsafe Rust in app code without `// SAFETY:` justification; cargo audit clean at release.
- NFR-SEC-02 No usage analytics or telemetry. Crash reports are opt-in (FR-SEC-08). Any other network call besides user navigation (update check) is opt-in and documented.
- NFR-A11Y-01 Full keyboard operation; VoiceOver labels on all icon-only controls; contrast WCAG 2.2 AA (text 4.5:1, UI 3:1).
- NFR-UX-01 Dark only; all colors from `Lethe` variables; SF Pro Rounded only (CSS `ui-rounded` / system rounded UI font); Lucide icons 1.5 stroke.
- NFR-REL-01 Session restore after force-quit; no data loss of bookmarks/history on crash (atomic writes).
- NFR-PLAT-01 macOS (Apple Silicon); universal binary P2.
- NFR-COMPAT-01 Websites serve their current pages. Web page tabs send the user agent of Safari on the same Mac (system WebKit, `Version/<major.minor> Safari/605.1.15`), with no Lethe-specific token, so sites neither treat Lethe as an unknown browser nor can tell it apart from Safari by this string. A page that sets no background of its own is drawn on white, also in dark mode.
- NFR-DIST-01 Signed and notarized .app/.dmg for release.
- NFR-DIST-02 Ship as Lethe. Crates, URL scheme, environment variables, bundle (`Lethe.app`, `Lethe.icns`), menus, UI, CSP, scripts and current documentation use the Lethe name; no code path reads profiles, data, schemes or environment variables of the former name. Profile directory: `~/Library/Application Support/Lethe/`. Bundle identifier: `app.lethebrowser.Lethe` (domain is a placeholder until the repository address, OD-12, is decided). Data stored under the previous identifier (WebKit cookies and logins, Keychain items) is not carried over. Keep the Figma variable collection name and historical records unchanged. The retired crescent brand folder and its zip were deleted with Kay's approval on 2026-12-09. See section 13.5.
- NFR-PERF-04 Memory with many tabs: footprint with 40 tabs (sleep on) measured on a fixed fixture set. Target (set 2026-12-09 from measurements, release build, Apple Silicon Mac): 40 fixture tabs with 39 asleep and 1 awake use at most 150 MB in total (app process plus all WebKit helpers). Measured: 123 MB median (102 to 124 MB); the same 40 tabs all awake: 1,146 MB. The fixture is 40 light synthetic pages, so this is a floor; real sites use more and the target covers the fixture only.
- NFR-OSS-01 Public repository has a license, README, contributing guide, and no secrets or personal data. The app ships the license notices of the code and icons it includes (`THIRD_PARTY_LICENSES.txt`, also in the bundle and in About).

## 8. Design system reference (summary)
- bg/base #0E0E10, bg/sidebar #141416, bg/surface #1A1A1D, bg/elevated #222226; text primary #F4F4F5; accent #F4F4F5; semantic danger/success/warning.
- Spacing 2/4/8/12/16/24/32; radius 4/6/8/12/16/full; text styles Display (28/34, error page titles), Title, Heading, Body, Body Medium, Caption, URL.
- Sidebar 260px; content card radius 12 (`radius/lg`) inset 8px; frame 1512x982. On macOS 26 or later the window has the 26 pt corners of the system's own apps and the card radius is 18; full screen and older systems keep 12 (U-21).

## 9. Out of scope (MVP) and deferred
AI assistant/features (FR-ADV-02 dropped), Spaces and tab folders, extensions, sync, light theme, accent colors, Windows/Linux (after 1.0.0), usage telemetry and analytics (NFR-SEC-02), DevTools UI beyond engine inspector, reading mode, translation engine, ad-blocking filter list management UI.

## 10. Risks (summary; full list in 01-BRD.md and 03-TECH-ARCHITECTURE.md)
- R1 WKWebView limits (extensions, download API, content blocking) vs Chromium engines.
- R2 Rust GUI/WebView integration complexity for custom sidebar chrome.
- R3 Scope creep: Figma designs cover post-MVP features (split view, PiP; AI panel dropped, A5).
- R4 Solo capacity: milestone dates not set until M0 spike done.
- R5 WKWebView may not expose per-tab memory/CPU (FR-TAB-15, NFR-PERF-04).
- R6 Sleeping a tab loses unsaved form input (FR-TAB-13). Mitigation built 2026-12-09: a page script reports edited fields, selected files, rich-text content and playing media, and such tabs are not slept; a script that cannot run counts as unsafe. Limits are in ADR-005.

## 11. Acceptance
MVP accepted when all P0 FRs pass in 04-TEST-PLAN-FUNCTIONAL.md and 05-TEST-PLAN-UIUX.md, NFR-PERF/SEC/A11Y/OSS targets verified, and release build is signed and notarized.

## 12. Traceability
Every FR has: Figma frame (above), test cases (TC-<FR-ID>-nn) in docs 04/05, and a tracker row in 06-PROGRESS-TRACKER.md.

## 13. Screen specifications

### 13.1 Unreachable site (FR-ERR-02), frame `Error · Site can’t be reached`
- Title: "This site can’t be reached".
- Message: "The server address couldn’t be found. Check the address for typos, or check your DNS and connection."
- Buttons in order: Retry (primary), Go back, Search instead.
- Retry loads the same address again. Go back returns to the previous page (disabled when there is none). Search instead sends the address to the default search engine, without its scheme and trailing slash (for example `exmaple.com`).
- Details rows: Address, and Error with the WebKit code, for example `NSURLErrorDomain −1003`. Layout: section 13.3.
- A server's own 404 page is not replaced: Lethe shows it as the server sent it (Kay, 2026-12-10, 01-BRD.md OD-15). This error page is only for a host that cannot be reached.

### 13.2 Browsing data page (FR-HIS-03), frame `Adjust / U-15 · Browsing data`
Replaces the Clear browsing data dialog (2026-12-11). It opens from History, Settings > Privacy & Security, the menu and the command palette.
- Storage: Cache, and Cookies and site data with the number of sites. Both are totals of the active profile measured on disk; WebKit reports no size per site.
- Clear browsing data: range Last hour, 24 hours, 7 days (default), All time. Checkboxes and defaults: Browsing history (on), Cookies and site data (on), Cached images and files (on), Saved passwords (off).
- Clear data (disabled when every box is off) asks "Clear the selected data? This can’t be undone." with Cancel (nothing is deleted) and Clear.
- Saved passwords removes every saved password of the active profile, whatever the time range; the page says so when the box is ticked.
- Sites: search, one row per site with the kinds of data it keeps and Remove; "Remove all site data" asks first.

### 13.3 Error pages: shared layout (FR-ERR-01..04, FR-SEC-05)
Decided 2026-12-09. Every error page uses one layout:
- No icon, illustration, icon circle, filled card or bordered list.
- One left-aligned column, 480 px wide, centred horizontally and set slightly above the vertical centre.
- Order: title (`Lethe/Display`), one or two sentences of explanation, actions (one primary first), a 1 px divider, then detail rows.
- A detail row is a label (`text/tertiary`) and a value (`text/secondary`). `state/danger` is used only for a value that reports a failure, and the words must say so without the color.
- Error codes are the codes WebKit reports (`NSURLErrorDomain`), never Chromium `ERR_*` names. Show the code actually received.
- A long address wraps inside its value column; it is never clipped without a way to read it.

| Page | Title | Actions | Detail rows |
|---|---|---|---|
| No internet | No internet connection | Try again, Diagnose | Network, Wi-Fi, Proxy (what to check), Error |
| Unreachable site | This site can’t be reached | Retry, Go back, Search instead | Address, Error |
| Certificate | Your connection isn’t private | Go back, Advanced; after Advanced: Go back, Proceed anyway (unsafe) | Certificate issuer, Certificate name, Certificate date (only if expired or not valid yet), Error |
| Crashed tab | This tab crashed | Reload, Close tab | Address, Reason |
| Network diagnosis | Diagnosis complete | Try again, Run again | Network adapter, Proxy, DNS lookup, Next step |

- Certificate and diagnosis rows show only what the app can actually determine. Certificate rows (built 2026-12-10, T-103): issuer is "Not trusted", or the issuing certificate's name when the server sends one; name is "Doesn’t match this site", or the name the certificate was issued to; date is "Expired" or "Not valid yet". Only failed values use `state/danger`. If no failure can be determined, a row "Certificate: Could not be verified" is shown as well.
- There is no Page not found page: a server's own 404 page is shown as the server sent it (01 OD-15, built 2026-12-10 in T-104).
- The rows Network, Wi-Fi and Proxy on the No internet page are hints about what to check, not test results. Diagnose (built 2026-12-10, T-403) runs the checks only when pressed: a default network route, a configured proxy and a DNS lookup of the failed host. Wi-Fi signal strength is not read.

### 13.4 Native window controls (FR-MENU-06)
- The window can be made as small as 720×480, so it can take half of a 1440 pt screen; the page and the toolbar resize with it (2026-12-11, U-13).
- Use the standard macOS close, minimize and zoom/full-screen controls in normal, new, private and Settings windows, with the sidebar open and over the peek card, so the buttons are the same in both. The OS owns spacing, sizing, hover, inactive appearance, Option-click and accessibility. Figma circles indicate position only.
- Position the left edge and vertical center of Close at (16, 26) with the sidebar open (the header above the page holds the address bar, not the sidebar). While the hidden sidebar peeks in, show the same native buttons over the peek card, 3 px further right (Close center at x 26, y 26) so they sit 11 px in from the card edge like the tab rows; hide them again when the peek closes. With the sidebar hidden and no peek, no window buttons are shown. Measure system button size on each tested macOS version; older mock coordinates are not the target.
- The hover peek works only while the sidebar is collapsed, which is the case when Settings > Sidebar & Tabs > Auto-hide sidebar is "On hover" or when the person collapsed it by hand (toggle button, Cmd+S). Choosing "Never" opens the sidebar, even when it was collapsed by hand and "Never" was already selected, and then locks it open: the toggle button is hidden, and Cmd+S, View > Toggle Sidebar (disabled) and the "Toggle sidebar" palette command do nothing. A sidebar collapsed in an earlier session does not carry over to a launch with "Never". With "On hover" the toggle button and Cmd+S work again. The peek card overlays the page and does not push it, and it omits back, forward and reload (the collapsed toolbar keeps them).
- Native full screen has no system buttons, so the web chrome draws them there (sidebar top row, and the peek card) at the native size and pitch (14 px, 23 px pitch, center y 26): fill, 1 px darker rim and glyph colors follow the community file "Mac OS Traffic Light Buttons", the full-screen glyph is the system's two-triangle form, and Minimize is disabled. The native reveal strip is removed.
- Reserve hit-test clearance and allow dragging on empty areas above the sidebar and toolbar. Double-click follows the system setting. Enter native full screen without manually resizing the window; remove the reserved space while full screen and restore it on exit.
- Expose Cmd+M (Minimize), Ctrl+Cmd+F (Enter/Exit Full Screen) and Cmd+Shift+W (Close Window) in the native menu. Cmd+W still closes a tab (FR-TAB-01); Cmd+Q quits.
- Closing the last window quits Lethe at once (Kay, 2026-12-10, B-17; 01-BRD.md OD-19). This is the built behavior: the session is written on close and restored at the next launch; Lethe does not stay running in the Dock without a window, so there is no Dock reopen.

### 13.5 Brand assets (NFR-DIST-02)
- Copy the source SVGs from `Lethe-brand-assets/` to `assets/brand/`; preserve originals and logo colors (`#151412`, `#E6DFD2`). Do not change UI tokens.
- Use `lethe-app-icon.svg` for the app icon, Dock, DMG and About; `lethe-favicon-16.svg` at 16 px and `lethe-favicon.svg` at 32 px and for internal pages. Check legibility at both sizes. Compare the icon in the Dock against Apple's macOS icon grid (about 824 px of icon body on a 1024 px canvas).
- Use `lethe-icon-transparent.svg` for the in-app symbol and `lethe-wordmark-dark.svg` without its background rectangle on UI surfaces. Use the dark stacked logo, pattern and wave only where Figma calls for them. Use dark/light horizontal logos for the README; other light variants are for material outside the dark-only app.
