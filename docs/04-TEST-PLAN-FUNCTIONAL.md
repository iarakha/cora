# Lethe Browser — Functional Test Plan

> **Naming:** the product is **Lethe**: `lethe-*` crates, `lethe://`, `Lethe.app` and `LETHE_*`. The profile lives in `Lethe/` (database `lethe.db`); support for profiles, schemes and variables of the former name was removed on 2026-12-09. The bundle identifier is `app.lethebrowser.Lethe`. The Figma variable collection keeps its original name.

Version: 1.0.0 | Date: 2026-12-09 | Owner: Kay | Status: Draft for approval
Source of truth: 02-PRD.md (FR/NFR IDs and priorities). Related: 05-TEST-PLAN-UIUX.md, 06-PROGRESS-TRACKER.md

## 1. Scope, strategy and test levels

- In scope: all 80 functional requirements in PRD section 6 (P0 32, P1 38, P2 10; FR-ADV-02 dropped 2026-12-03, its 2 TCs kept as N/A) and all 12 NFRs in PRD section 7.
- Out of scope here: visual fidelity to Figma and UI styling (see 05-TEST-PLAN-UIUX.md).
- Strategy: risk-based. P0 defects block release. All P0 cases run on every release candidate; P1 cases run per milestone; P2 cases run when their feature is enabled.
- Design techniques: equivalence partitioning (URL forms, file types), boundary values (URL length, 500 tabs, zoom 25–300 %, sidebar 260 px), error guessing (crashes, network drop, disk full), state transition (tab lifecycle, sidebar collapsed/expanded/peek).

| Level | Scope | Tooling | Execution |
|---|---|---|---|
| Unit | URL parsing, search fallback, HTTPS-first candidate order, history store query, session serialization, settings migration, blocklist matching, bookmark/history importers, closed-tab stack | `cargo test` (Rust unit tests) | Automated, every commit |
| Integration | Download manager (naming, pause/resume, quarantine), history/bookmark/settings stores with atomic writes, crash-safe write interruption | `cargo test --test <name>` with temp profile dir | Automated, every commit |
| End-to-end (manual) | WebView behavior, UI flows, shortcuts, menus, popovers, private window, session restore, PiP, split view, permissions prompts | Human tester against local fixture server | Manual, per release candidate and per milestone |
| Non-functional (mixed) | Performance, security, accessibility, distribution per NFR section | Scripts, Instruments, codesign/spctl, cargo audit | Auto where feasible, otherwise manual |

Automated coverage is limited to Rust-level logic. Anything that renders WebView content, shows native UI, or depends on macOS permissions is manual. Automated cases are marked `Auto`; all others are `Manual`.

## 2. Test environment

### 2.1 Hardware and OS

| Config | Value | Note |
|---|---|---|
| CPU | Apple Silicon (M1 or later) | NFR-PLAT-01; Intel not supported in MVP |
| OS minimum | macOS 14 (Sonoma) | A3, confirmed 2026-12-03 |
| OS matrix | macOS 14.x, macOS 15.x (Sequoia), macOS 26.x (Tahoe) | Dev host runs macOS 26.7.1 |
| Unsupported check | macOS 13 VM, if available | Expect clear refusal (NFR-PLAT-01 edge case) |
| Display | 1512×982 frame (PRD section 8) plus one external 1920×1080 display | Sidebar width checks (FR-TAB-09) |
| Accounts | Standard user + test login saved in the system secure storage only | FR-SEC-07 |

### 2.2 Local test fixture server

Spec for a small local fixture server (built in M1; stdlib `http.server` or a Rust test helper). Not yet built; the routes below are the contract used by the test cases.

| Listener | Purpose |
|---|---|
| `http://127.0.0.1:8080` | Plain HTTP pages (insecure warnings, HTTPS-first tests) |
| `https://127.0.0.1:8444` | HTTPS with a certificate from a local test CA added to the test keychain (trusted) |
| `https://127.0.0.1:8443` | HTTPS with self-signed certificate, not trusted (certificate error cases) |

| Route | Behavior |
|---|---|
| `/ok`, `/ok2`, `/ok3` | Static pages with distinct titles and favicons |
| `/slow?delay=N` | Responds after N seconds |
| `/find.html` (7 'cora' matches, mixed case), `/find-big.html` (10 000 matches) | Find-in-page |
| `/links.html` | Links to `/ok` for hover tests |
| `/media.html`, `/video.html` | Audio auto-play; playing video for PiP |
| `/counter.html` | Updates title on timer for unread dot |
| `/cookie` (sets `cora_test=1`), `/cookie-check` (reports cookie) | Cookie persistence |
| `/login` | Form with username and password (Keychain autofill) |
| `/missing` | Returns 404 |
| `/redirect-to-https` | 301 from http 8080 to https 8444 |
| `/crash` | Debug-only route that terminates WebContent process |
| `/drop` | Sends 1 MB then closes connection |
| `/dl/report.pdf` (2 MB), `/dl/big.bin` (500 MB, generated at fixture start) | Downloads; SHA-256 recorded at generation |
| `/exe/setup.dmg` | Executable-type download for FR-DL-04 |

### 2.3 External test sites (external dependency)

| Site | Use | Dependency |
|---|---|---|
| `https://example.com/` | Neutral public page for scheme-less input (FR-NAV-07) | External; requires network. Flag: may be unreachable in CI |
| `https://nonexistent.invalid/` | Unreachable host (FR-ERR-02); reserved TLD per RFC 2606 | Local resolution; no external reliance |
| `https://expired.badssl.com/`, `https://self-signed.badssl.com/`, `https://wrong.host.badssl.com/` | Public certificate error cases (FR-SEC-05) | **External dependency: https://badssl.com** (third-party maintained). Used only as a cross-check; local 8443 fixture is primary |

Test data reset: each cycle starts from a fresh profile directory plus one seeded profile (history, bookmarks, 5-tab session) to cover restore and migration.

## 3. Entry and exit criteria, severity, defect lifecycle

### 3.1 Entry criteria
- Build compiles on target macOS versions with `cargo build --release`.
- Unit and integration suites green on the build.
- Fixture server running; test data reset.
- Smoke set (section 5) executed first; any smoke failure of S1/S2 stops the cycle.

### 3.2 Exit criteria
- All P0 cases executed; 100 % Pass.
- All P1 cases executed; at least 95 % Pass; every failed P1 has a defect with severity S3 or lower and a Kay-approved deferral.
- No open S1 or S2 defects.
- NFR thresholds in section 4 (NFR rows) met or waived in writing by Kay.
- P2 cases may be Blocked/deferred without blocking exit; deferrals listed in the execution log.

### 3.3 Severity

| Sev | Definition | Example |
|---|---|---|
| S1 Critical | Crash, data loss (bookmarks, history, session, settings), private data leak, silent certificate bypass, app unusable | Force quit loses bookmarks; private window history written to disk |
| S2 Major | Core P0 function broken with no workaround | Cmd+T does nothing; downloads never complete |
| S3 Minor | Function broken with workaround, or edge-case only; P1/P2 function broken | Tab drag reorder fails only when pinned area is empty |
| S4 Trivial | Cosmetic or wording issue with no functional impact | Typo in Settings label |

Priority (P0–P2, from PRD) sets test order; severity sets defect urgency. A P2 defect can be S1.

### 3.4 Defect lifecycle

New → Assigned → In Progress → Fixed → Ready for Verify → Verified → Closed.
Side states: Reopened (verify fails), Deferred (needs Kay approval), Duplicate, Won't Fix (needs Kay approval). Each defect records: ID (`DEF-###`), TC ID, build, severity, steps, expected vs actual, and log or screenshot path.

## 4. Test cases

Columns: TC ID | FR/NFR ID | Title | Preconditions | Steps | Expected result | Type (Auto/Manual) | Priority. Priority for NFR rows is `NFR` (thresholds come from PRD). SMOKE marks cases in section 5.

Auto cases name the Rust test target or script they require. Those targets are created in M1 with the code they test; until then they are Blocked.


### NAV

| TC ID | FR/NFR ID | Title | Preconditions | Steps | Expected result | Type | Priority |
|---|---|---|---|---|---|---|---|
| TC-FR-NAV-01-01 | FR-NAV-01 | Navigate to typed HTTPS URL [SMOKE] | Lethe running; one blank tab; fixture HTTPS server up on 127.0.0.1:8444 (trusted local CA) | 1) Click address bar<br>2) Type https://127.0.0.1:8444/ok<br>3) Press Enter | /ok page renders; address bar shows typed URL; tab title updates | Manual | P0 |
| TC-FR-NAV-01-02 | FR-NAV-01 | Plain text falls back to default search engine | Default engine = test engine with query param q | 1) Focus address bar<br>2) Type 'cora browser test'<br>3) Press Enter | Navigates to engine URL with q=cora+browser+test; no error page | Manual | P0 |
| TC-FR-NAV-01-03 | FR-NAV-01 | Empty input does not navigate | Blank tab open | 1) Focus address bar<br>2) Press Enter with empty field | No navigation; tab stays on current URL; no error dialog | Manual | P0 |
| TC-FR-NAV-01-04 | FR-NAV-01 | URL input parsing (unit) | Rust unit test module url_input present | 1) Run cargo test url_input<br>2) Cases: 'example.com', 'cora browser', '', 'http://[::1', 'bücher.de', 'x'*4096 | example.com -> https://example.com/; 'cora browser' -> search query; '' -> no-op; 'http://[::1' -> search fallback; bücher.de -> xn--bcher-kva.de; no panic on 4096-char input | Auto | P0 |
| TC-FR-NAV-02-01 | FR-NAV-02 | Back and Forward enabled state follows history [SMOKE] | Tab with 3 history entries (/ok, /ok2, /ok3); on /ok3 | 1) Observe Back enabled, Forward disabled<br>2) Click Back twice<br>3) Observe Forward enabled | Back enabled on /ok3; after two Backs on /ok, Back disabled and Forward enabled | Manual | P0 |
| TC-FR-NAV-02-02 | FR-NAV-02 | Reload changes to Stop while loading and aborts load | Fixture route /slow?delay=10 available | 1) Navigate to /slow?delay=10<br>2) Observe Reload button shows Stop<br>3) Click Stop | Loading stops within 1 s; Stop reverts to Reload; page shows partial or empty content, not a crash | Manual | P0 |
| TC-FR-NAV-02-03 | FR-NAV-02 | Edge: fresh tab has no Back, Forward, or Reload-only behavior errors | New blank tab | 1) Inspect Back and Forward controls<br>2) Click disabled Back<br>3) Press Cmd+R | Back and Forward disabled; disabled click does nothing; Cmd+R reloads blank page without error | Manual | P0 |
| TC-FR-NAV-03-01 | FR-NAV-03 | Lock icon shown for valid HTTPS [SMOKE] | Fixture /ok on https 8444 (trusted CA) | 1) Navigate to https://127.0.0.1:8444/ok<br>2) Inspect address bar icon | Lock icon visible; color per token set; VoiceOver label reads 'Secure connection' | Manual | P0 |
| TC-FR-NAV-03-02 | FR-NAV-03 | Warning icon shown for HTTP | Fixture /ok on http 8080 | 1) Navigate to http://127.0.0.1:8080/ok<br>2) Inspect address bar icon | Warning icon shown; not the lock icon | Manual | P0 |
| TC-FR-NAV-03-03 | FR-NAV-03 | Invalid certificate shows warning and opens site info on click | Fixture self-signed https 8443 with interstitial bypass disabled | 1) Open https://127.0.0.1:8443/<br>2) Use Advanced to proceed<br>3) Click address bar icon | Warning icon shown; click opens site info popover (FR-SEC-01) | Manual | P0 |
| TC-FR-NAV-03-04 | FR-NAV-03 | Icon state updates after redirect HTTP to HTTPS | Fixture redirect http 8080 to https 8444 | 1) Navigate to http://127.0.0.1:8080/redirect-to-https<br>2) Observe icon after load | Final URL is https; lock icon shown, not warning | Manual | P0 |
| TC-FR-NAV-04-01 | FR-NAV-04 | Cmd+L focuses and selects all address text [SMOKE] | Page loaded with URL shown | 1) Click page content<br>2) Press Cmd+L<br>3) Type 'abc' | Address bar focused; prior URL fully selected before typing; field now reads 'abc' | Manual | P0 |
| TC-FR-NAV-04-02 | FR-NAV-04 | Esc restores URL after edit | Address bar focused with URL | 1) Type 'xyz' over URL<br>2) Press Esc | Field reverts to current page URL; focus leaves address bar | Manual | P0 |
| TC-FR-NAV-04-03 | FR-NAV-04 | Cmd+L with sidebar collapsed reveals address bar | Sidebar collapsed (FR-TAB-08) | 1) Press Cmd+S to collapse<br>2) Press Cmd+L | Top toolbar address bar appears focused with URL selected | Manual | P0 |
| TC-FR-NAV-05-01 | FR-NAV-05 | Inline autocomplete from history | History contains https://127.0.0.1:8444/ok | 1) Focus address bar<br>2) Type '127.0.0.1:8444/o' | Inline completion suggests /ok; Tab or Right Arrow accepts; Enter navigates | Manual | P1 |
| TC-FR-NAV-05-02 | FR-NAV-05 | No suggestions from private window history | Private window; history entry created in normal window only | 1) Open private window<br>2) Type prefix of normal-window URL | No completion from normal-window history in private window (private history only) | Manual | P1 |
| TC-FR-NAV-06-01 | FR-NAV-06 | Spinner shown while loading, removed on finish | Fixture /slow?delay=3 | 1) Navigate to /slow?delay=3<br>2) Observe tab row<br>3) Wait for load | Spinner visible during load; removed when load completes | Manual | P0 |
| TC-FR-NAV-06-02 | FR-NAV-06 | Title and favicon update after load | Fixture /ok with title and favicon link | 1) Navigate to /ok<br>2) Check tab row title and icon | Tab title equals document title; favicon matches site icon | Manual | P0 |
| TC-FR-NAV-06-03 | FR-NAV-06 | Edge: slow page does not freeze sidebar | Fixture /slow?delay=10 open in tab 1; tab 2 blank | 1) Start load in tab 1<br>2) Click tab 2 while loading<br>3) Click tab 1 | Tab switch responds (under 100 ms, NFR-PERF-02); spinner remains on tab 1 until load ends | Manual | P0 |
| TC-FR-NAV-06-04 | FR-NAV-06 | Restored tabs show their site icons | Two sites with icons open; one private window | 1) Quit and reopen<br>2) Look at the sidebar before clicking the other tabs | Both icons shown; no icon of the private window kept | Auto (unit) + Manual | P0 |
| TC-FR-NAV-07-01 | FR-NAV-07 | Scheme-less host tries HTTPS first | Host example.com resolves; HTTPS available | 1) Type 'example.com' in address bar<br>2) Press Enter | Loads https://example.com/; no http request in network log | Manual | P1 |
| TC-FR-NAV-07-02 | FR-NAV-07 | Plain HTTP to a public host warns before loading | A host that answers only on http (not a local address) | 1) Type http://<host>/<br>2) Press Enter<br>3) Click Continue to site | Warning page before any request is sent; Continue loads the page; the same host is not asked again until quit | Manual | P1 |
| TC-FR-NAV-07-03 | FR-NAV-07 | HTTPS scheme-less URL logic (unit) | Unit test module url_input | 1) Run cargo test https_first<br>2) Input 'localhost:8080' and 'example.com' | Candidate order is https then http for scheme-less input; explicit http:// kept as http | Auto | P1 |
| TC-FR-NAV-08-01 | FR-NAV-08 | Hover over link shows destination in status pill | Fixture /links.html with link to /ok | 1) Move pointer over the link<br>2) Observe status pill | Pill shows http or https URL of target; hides after pointer leaves | Manual | P2 |
| TC-FR-NAV-08-02 | FR-NAV-08 | No pill over non-link content | Fixture /links.html | 1) Hover plain text<br>2) Observe | No status pill shown | Manual | P2 |
| TC-FR-NAV-09-01 | FR-NAV-09 | Header address bar | Sidebar open | 1) Open a page with query and fragment | Toolbar above content shows full URL and back, forward, reload, bookmark, downloads, share, page actions; sidebar has no address bar | Manual | P1 |
| TC-FR-NAV-09-02 | FR-NAV-09 | Toolbar buttons work | Top mode; history of 2 pages | 1) Back<br>2) Forward<br>3) Reload<br>4) Downloads | Each action works with correct enabled state | Manual | P1 |
| TC-FR-NAV-09-03 | FR-NAV-09 | Cmd+L with the sidebar open | Sidebar open | 1) Press Cmd+L | Top address bar focused, URL selected | Manual | P1 |
| TC-FR-NAV-09-04 | FR-NAV-09 | Lethe pages keep the toolbar | Sidebar open, then hidden | 1) Open History, Bookmarks, Archived tabs, Task manager, Passwords<br>2) Press Back, then Reload on one<br>3) Click another tab | Each fills only the area under the toolbar and shows its `lethe://` address; Back returns to the page; Reload refreshes the Lethe page; switching tab closes it | Manual | P1 |
| TC-FR-NAV-09-05 | FR-NAV-09 | Popovers hang from their control | Sidebar open, then hidden | 1) Open Site info, Add bookmark, Downloads, Share, Page actions<br>2) Open Downloads from the sidebar footer | Each starts 4 px under the toolbar, aligned with its control; footer Downloads stays at the bottom left | Manual | P1 |
| TC-FR-NAV-09-06 | FR-NAV-09 | Address field states | None | 1) Open a new tab<br>2) Open a host that does not exist | New tab: empty field, search icon, Back and Forward off. Error page: failed address with the warning icon | Manual | P1 |

### TAB

| TC ID | FR/NFR ID | Title | Preconditions | Steps | Expected result | Type | Priority |
|---|---|---|---|---|---|---|---|
| TC-FR-TAB-01-01 | FR-TAB-01 | Cmd+T opens new tab and focuses address bar [SMOKE] | One tab open | 1) Press Cmd+T | New tab page shown as active; address bar focused | Manual | P0 |
| TC-FR-TAB-01-02 | FR-TAB-01 | Cmd+W closes active tab; closing last tab keeps window | Two tabs; second active | 1) Press Cmd+W<br>2) Press Cmd+W on last remaining tab | First press closes tab 2 and activates tab 1; second press leaves one blank tab in window (no quit) | Manual | P0 |
| TC-FR-TAB-01-03 | FR-TAB-01 | Cmd+Shift+T restores last closed tab URL | Tab on /ok2 closed | 1) Close tab on /ok2<br>2) Press Cmd+Shift+T | Tab reopens at /ok2 at the original position | Manual | P0 |
| TC-FR-TAB-01-04 | FR-TAB-01 | Rapid Cmd+T and Cmd+W does not crash | Blank tab | 1) Press Cmd+T 20 times in 2 s<br>2) Press Cmd+W 20 times in 2 s | No crash; tab count returns to 1; no orphan WebView processes after 10 s | Manual | P0 |
| TC-FR-TAB-01-05 | FR-TAB-01 | Closed-tab stack bounded | Unit test for closed-tab stack | 1) Run cargo test closed_tabs<br>2) Close 60 tabs | Stack holds most recent 50 entries; oldest dropped; no panic | Auto | P0 |
| TC-FR-TAB-02-01 | FR-TAB-02 | Click tab in sidebar switches content [SMOKE] | Three tabs open with different pages | 1) Click tab 2 in sidebar | Content switches to tab 2; tab 2 row shows active style | Manual | P0 |
| TC-FR-TAB-02-02 | FR-TAB-02 | Active tab contrast meets AA | Two tabs; active tab selected | 1) Sample text and background color of active row with Digital Color Meter<br>2) Compute ratio | Text contrast 4.5:1 or higher; non-text indicator 3:1 or higher | Manual | P0 |
| TC-FR-TAB-02-03 | FR-TAB-02 | 500 tabs remain usable | 500 tabs opened via fixture script | 1) Open 500 tabs<br>2) Scroll sidebar to bottom<br>3) Click a tab near top | Sidebar scrolls; tab switch under 100 ms; no UI freeze over 2 s | Manual | P0 |
| TC-FR-TAB-03-01 | FR-TAB-03 | Pin tab via context menu moves it to pinned grid [SMOKE] | Three unpinned tabs | 1) Right-click tab 2<br>2) Choose Pin | Tab 2 appears in pinned grid above tab list; removed from list | Manual | P0 |
| TC-FR-TAB-03-02 | FR-TAB-03 | Drag tab into pinned area pins it | Two unpinned tabs | 1) Drag tab 1 onto pinned area | Tab 1 pinned; drop outside areas cancels with no change | Manual | P0 |
| TC-FR-TAB-03-03 | FR-TAB-03 | Unpin returns tab to list at its position | Pinned tab 2 of list ordering | 1) Right-click pinned tab<br>2) Choose Unpin | Tab returns to normal list at previous index | Manual | P0 |
| TC-FR-TAB-03-04 | FR-TAB-03 | Pinned tabs stay single level (no nesting) | Pinned grid with 4 tabs | 1) Attempt to drag a pinned tab onto another pinned tab | No nesting, folders, or second grid level created; order changes only | Manual | P0 |
| TC-FR-TAB-03-05 | FR-TAB-03 | Closing a pinned tab keeps the pin | One pinned tab, active | 1) Press Cmd+W<br>2) Click the dimmed tile<br>3) Quit and reopen Lethe after closing it again | Another tab is shown and the tile stays, dimmed; the click loads its address; after restart the pin is still there, dimmed | Manual | P0 |
| TC-FR-TAB-03-06 | FR-TAB-03 | Closing another tab does not load a closed pin | A closed pin and one other tab | 1) Close the other tab | A new tab opens; the pin stays unloaded | Auto (unit) | P0 |
| TC-FR-TAB-04-01 | FR-TAB-04 | Loading spinner and audio indicator | Fixture /media.html auto-plays audio | 1) Open /media.html<br>2) Observe row during load<br>3) Observe after audio starts | Spinner during load; audio icon while playing | Manual | P1 |
| TC-FR-TAB-04-02 | FR-TAB-04 | Mute from context menu shows muted icon | Audio playing in tab 1 | 1) Right-click tab 1<br>2) Choose Mute | Muted icon shown; audio silent; Unmute reverses it | Manual | P1 |
| TC-FR-TAB-04-03 | FR-TAB-04 | Unread dot on pinned tab after background change | Pinned tab on /counter.html; another tab active | 1) Pin /counter.html<br>2) Switch to other tab<br>3) Trigger page update | Unread dot appears on pinned tab; clears when tab is activated | Manual | P1 |
| TC-FR-TAB-04-04 | FR-TAB-04 | Hover shows close button | Unpinned tab | 1) Hover over tab row | Close button appears; clicking it closes the tab | Manual | P1 |
| TC-FR-TAB-05-01 | FR-TAB-05 | Context menu items all execute | Tabs 1 to 5 open; tab 3 active | 1) Right-click tab 3<br>2) Choose Duplicate<br>3) Right-click duplicate<br>4) Choose Copy link | Duplicate opens same URL next to original; clipboard holds URL | Manual | P1 |
| TC-FR-TAB-05-02 | FR-TAB-05 | Close below closes only tabs below | Tabs 1 to 5; right-click tab 2 | 1) Choose Close below | Tabs 3 to 5 close; tabs 1 and 2 remain | Manual | P1 |
| TC-FR-TAB-05-03 | FR-TAB-05 | Move to new window keeps history | Tab with 3 history entries | 1) Right-click tab<br>2) Choose Move to new window<br>3) Press Back twice | Tab moves into new window; Back navigates through original history | Manual | P1 |
| TC-FR-TAB-05-04 | FR-TAB-05 | Mute and Unmute toggle label | Tab playing audio | 1) Open context menu<br>2) Choose Mute<br>3) Reopen context menu | Menu item now reads Unmute | Manual | P1 |
| TC-FR-TAB-05-05 | FR-TAB-05 | Pinned tab menu | One pinned tab | 1) Right-click the tile<br>2) Choose Close and unpin | No Close others or Close below; the tab and its pin are removed | Auto (`m2_verify`, item count) + manual | P1 |
| TC-FR-TAB-06-01 | FR-TAB-06 | Drag reorders tabs within list | Tabs A B C in order | 1) Drag C above A | Order becomes C A B; active tab unchanged; order persists after relaunch | Manual | P1 |
| TC-FR-TAB-06-02 | FR-TAB-06 | Drag between pinned and normal areas | One pinned, two normal tabs | 1) Drag normal tab into pinned grid<br>2) Drag pinned tab into list | Both moves succeed; pinned state follows area | Manual | P1 |
| TC-FR-TAB-06-03 | FR-TAB-06 | Drop on own position is no-op | Tabs A B C | 1) Drag B and drop at its own position | No change in order; no duplicate or lost tab | Manual | P1 |
| TC-FR-TAB-07-01 | FR-TAB-07 | Cmd+3 selects third tab | Five tabs open | 1) Press Cmd+3 | Tab 3 active | Manual | P1 |
| TC-FR-TAB-07-02 | FR-TAB-07 | Cmd+Shift+] and Cmd+Shift+[ move next and previous | Tabs 1 to 3; tab 1 active | 1) Press Cmd+Shift+]<br>2) Press Cmd+Shift+[<br>3) Press Cmd+Shift+[ at tab 1 | Tab 2 active, then tab 1, then wrap to tab 3 (wrap behavior: record actual result in execution log) | Manual | P1 |
| TC-FR-TAB-07-03 | FR-TAB-07 | Cmd+7 with three tabs does nothing | Three tabs; tab 2 active | 1) Press Cmd+7 | Active tab unchanged; no error beep or dialog | Manual | P1 |
| TC-FR-TAB-08-01 | FR-TAB-08 | Cmd+S collapses sidebar to top toolbar [SMOKE] | Sidebar open | 1) Press Cmd+S | Sidebar hidden; top toolbar visible with address bar; content fills width | Manual | P0 |
| TC-FR-TAB-08-02 | FR-TAB-08 | Hover left edge peeks sidebar as overlay | Sidebar collapsed | 1) Move pointer to left edge<br>2) Hold<br>3) Move pointer off sidebar | Sidebar appears as overlay; content does not reflow; hides when pointer leaves | Manual | P0 |
| TC-FR-TAB-08-03 | FR-TAB-08 | Rapid toggling does not flicker or stick | Sidebar open | 1) Press Cmd+S 10 times in 3 s | Final state matches parity of presses; no stuck overlay | Manual | P0 |
| TC-FR-TAB-08-04 | FR-TAB-08 | Cmd+Shift+S saves the page and does not toggle the sidebar | Page open; sidebar open | 1) Press Cmd+Shift+S<br>2) Inspect File and View menus | Save dialog opens for the page; sidebar state unchanged; File > Save Page As shows Shift+Cmd+S and View > Toggle Sidebar shows Cmd+S | Manual | P0 |
| TC-FR-TAB-09-01 | FR-TAB-09 | Sidebar is 260 px at 1512 px frame | Frame 1512x982 window | 1) Measure sidebar width with screenshot ruler or AX frame | Width 260 px +/- 1 px | Manual | P1 |
| TC-FR-TAB-09-02 | FR-TAB-09 | Sidebar width persisted across restart | Sidebar 260 px | 1) Quit<br>2) Relaunch<br>3) Measure width | Width remains 260 px; no change from persisted value | Manual | P1 |
| TC-FR-TAB-10-01 | FR-TAB-10 | Normal quit restores tabs, pins, order, active tab [SMOKE] | 5 tabs: 2 pinned; active tab 4 | 1) Quit with Cmd+Q<br>2) Relaunch | Same 5 tabs in same order; 2 pinned; tab 4 active | Manual | P0 |
| TC-FR-TAB-10-02 | FR-TAB-10 | Force quit restores session | 5 tabs as above | 1) Force quit with kill -9 on process<br>2) Relaunch | Session restored as above; at most last 5 s of navigation lost | Manual | P0 |
| TC-FR-TAB-10-03 | FR-TAB-10 | Corrupt session file starts clean | Session file truncated to 10 bytes | 1) Corrupt session file<br>2) Launch Lethe | App launches with one blank tab; corrupt file backed up; no crash | Manual | P0 |
| TC-FR-TAB-10-04 | FR-TAB-10 | Session serialization round-trip (unit) | Unit test module session | 1) Run cargo test session_roundtrip<br>2) Serialize 500-tab state with pins and active index, deserialize | Order, pinned flags, URLs, active index identical after round-trip | Auto | P0 |
| TC-FR-TAB-11-01 | FR-TAB-11 | Cmd+Shift+A opens tab overview grid | 6 tabs open | 1) Press Cmd+Shift+A | Grid shows 6 tab cards with titles and previews | Manual | P1 |
| TC-FR-TAB-11-02 | FR-TAB-11 | Search filters grid by title and URL | Tabs include 'Docs' and 'Mail' titles | 1) Open overview<br>2) Type 'doc' | Only matching tabs shown; clearing search restores all | Manual | P1 |
| TC-FR-TAB-11-03 | FR-TAB-11 | Esc closes overview and restores focus | Overview open with focus in search | 1) Press Esc | Overview closes; previously active tab focused | Manual | P1 |
| TC-FR-TAB-12-01 | FR-TAB-12 | Background tabs sleep under memory pressure | Setting on; pressure simulated (`sudo memory_pressure -S -l warn`) | 1) Open 8 tabs and leave them 10 minutes<br>2) Trigger pressure and wait 5 minutes<br>3) Activate a slept tab | At warning one tab sleeps, then one more every 2 minutes; at critical up to three idle 60 s every 30 s; the tab just left stays; reload with history and scroll | Manual | P2 |
| TC-FR-TAB-12-02 | FR-TAB-12 | Setting disabled means no discard | Setting disabled; same pressure steps | 1) Repeat steps with setting off | No discard occurs; tabs stay loaded | Manual | P2 |
| TC-FR-TAB-12-03 | FR-TAB-12 | Exceptions hold under pressure, timer off | Timed sleep off; one tab with typed text, one playing audio, one on the never-sleep list | 1) Trigger pressure | Those three stay awake; other background tabs still sleep | Manual | P2 |
| TC-FR-TAB-13-01 | FR-TAB-13 | Inactive tab sleeps after delay | Shortest test delay | 1) Open 2 tabs<br>2) Leave tab 1 inactive past delay<br>3) Activate tab 1 | Tab 1 was discarded; reloads with URL, history and scroll | Auto (unit/live) + Manual | P0 |
| TC-FR-TAB-13-02 | FR-TAB-13 | Tab with edited form is not slept | Fixture form page | 1) Type in a field<br>2) Switch tab past delay<br>3) Return | Not discarded; typed value still present | Auto (unit/live) + Manual | P0 |
| TC-FR-TAB-13-03 | FR-TAB-13 | Sleep disabled keeps tabs loaded | Sleep off | 1) Wait past delay | No tab discarded | Auto (unit/live) + Manual | P0 |
| TC-FR-TAB-13-04 | FR-TAB-13 | Sleeping tab is marked | One tab and one pinned tab asleep | 1) Look at the sidebar<br>2) Hover, and read with VoiceOver<br>3) Activate the tab | Icon stays, dimmed (first letter if the site has none); label says asleep; tooltip "Sleeping · Click to wake"; mark gone after activation | Auto (`m1_ui_verify`) + manual | P0 |
| TC-FR-TAB-13-05 | FR-TAB-13 | At most four background tabs stay awake | Sleep on, 30 min delay | 1) Open 8 tabs<br>2) Wait 6 minutes<br>3) Look at the sidebar | The three least recently used are asleep; the active tab and four recent ones stay awake | Auto (unit) + manual | P0 |
| TC-FR-TAB-14-01 | FR-TAB-14 | localhost tab stays awake | Local server running | 1) Open localhost tab<br>2) Leave inactive past delay | Not discarded | Auto (unit/live) + Manual | P0 |
| TC-FR-TAB-14-02 | FR-TAB-14 | Listed site stays awake | Host in never-sleep list | 1) Leave inactive past delay | Not discarded | Auto (unit/live) + Manual | P0 |
| TC-FR-TAB-14-03 | FR-TAB-14 | Removed exception sleeps again | Host removed from list | 1) Leave inactive past delay | Discarded | Auto (unit/live) + Manual | P0 |
| TC-FR-TAB-14-04 | FR-TAB-14 | Web Audio and other-site frame keep a tab awake | Page with a Web Audio tone; page with a playing frame of another site | 1) Play, then leave the tab past the delay | Not discarded | Auto (`audio_verify` for detection) + Manual | P0 |
| TC-FR-TAB-15-01 | FR-TAB-15 | Task manager lists tabs | 5 tabs open | 1) Press Shift+Esc | Each tab listed with memory and CPU, or a clear note if unavailable | Manual | P1 |
| TC-FR-TAB-15-02 | FR-TAB-15 | Sleep and Wake all | Task manager open | 1) Sleep one tab<br>2) Wake all | State changes shown; no crash | Manual | P1 |
| TC-FR-TAB-16-01 | FR-TAB-16 | Unused tab is archived | Clock past 7 days (test hook) | 1) Launch | Tab leaves sidebar and appears in Archived tabs; pinned tabs stay | Manual | P1 |
| TC-FR-TAB-16-02 | FR-TAB-16 | Restore archived tab | One archived tab | 1) Click Restore | Tab returns to sidebar and loads | Manual | P1 |
| TC-FR-TAB-16-03 | FR-TAB-16 | Search archive | Several archived tabs | 1) Type part of a title | Only matches shown; nothing deleted | Manual | P1 |
| TC-FR-TAB-17-01 | FR-TAB-17 | Confirm closing many tabs | 5 tabs | 1) Close others<br>2) Cancel | Dialog shown; no tab closed | Manual | P2 |
| TC-FR-TAB-17-02 | FR-TAB-17 | Do not ask again persists | Dialog shown | 1) Turn option on<br>2) Confirm<br>3) Repeat | No dialog the second time | Manual | P2 |
| TC-FR-TAB-16-04 | FR-TAB-16 | Empty archive | No archived tabs | 1) Open Archived tabs | Empty state message shown | Manual | P1 |

### CMD

| TC ID | FR/NFR ID | Title | Preconditions | Steps | Expected result | Type | Priority |
|---|---|---|---|---|---|---|---|
| TC-FR-CMD-01-01 | FR-CMD-01 | Cmd+K opens palette over scrim [SMOKE] | Page loaded | 1) Press Cmd+K | Palette opens with input focused; scrim dims page | Manual | P0 |
| TC-FR-CMD-01-02 | FR-CMD-01 | Cmd+T opens new tab in palette mode | One tab | 1) Press Cmd+T | New tab is created and active; palette opens in new-tab mode with input focused | Manual | P0 |
| TC-FR-CMD-01-03 | FR-CMD-01 | Esc and scrim click close palette | Palette open | 1) Press Esc<br>2) Reopen<br>3) Click scrim | Palette closes both times; focus returns to previous element | Manual | P0 |
| TC-FR-CMD-02-01 | FR-CMD-02 | Groups shown in fixed order | Tabs, history, bookmarks exist matching 'ex' | 1) Open palette<br>2) Type 'ex' | Groups appear in order Search, Open tabs, History, Bookmarks, Commands with headers | Manual | P0 |
| TC-FR-CMD-02-02 | FR-CMD-02 | Up, Down, and Enter activate selection | Palette open with results | 1) Press Down twice<br>2) Press Enter | Third result selected and activated | Manual | P0 |
| TC-FR-CMD-02-03 | FR-CMD-02 | Cmd+Enter opens result in new tab | Palette with history result | 1) Select history item<br>2) Press Cmd+Enter | Item opens in new tab; current tab unchanged | Manual | P0 |
| TC-FR-CMD-02-04 | FR-CMD-02 | No matches shows only Search group | Palette open | 1) Type 'zzqqxx' | Only Search group with query action shown; no crash | Manual | P0 |
| TC-FR-CMD-03-01 | FR-CMD-03 | Toggle sidebar command runs | Palette open; sidebar open | 1) Type 'toggle sidebar'<br>2) Press Enter | Sidebar collapses; same as Cmd+S | Manual | P1 |
| TC-FR-CMD-03-02 | FR-CMD-03 | Shortcut hints shown beside commands | Palette open | 1) Type 'settings' | Open Settings row shows its shortcut hint | Manual | P1 |
| TC-FR-CMD-03-03 | FR-CMD-03 | Clear data command opens the browsing data page | Palette open | 1) Type 'clear'<br>2) Press Enter | The browsing data page opens (FR-HIS-03) | Manual | P1 |
| TC-FR-CMD-04-01 | FR-CMD-04 | Enter on open tab result switches tab | Tab on /ok open; palette open | 1) Type '/ok'<br>2) Select Open tabs result<br>3) Press Enter | Existing tab activated; tab count unchanged | Manual | P1 |
| TC-FR-CMD-04-02 | FR-CMD-04 | Tab result for closed tab opens new tab | No tab on /ok2; history entry only | 1) Type '/ok2'<br>2) Select history result<br>3) Press Enter | New tab opens /ok2; no duplicate tab for other URLs | Manual | P1 |

### FIND

| TC ID | FR/NFR ID | Title | Preconditions | Steps | Expected result | Type | Priority |
|---|---|---|---|---|---|---|---|
| TC-FR-FIND-01-01 | FR-FIND-01 | Cmd+F opens find bar; highlights incrementally [SMOKE] | Fixture /find.html with 7 occurrences of 'cora' | 1) Press Cmd+F<br>2) Type 'c'<br>3) Type 'cora' | Bar opens focused; highlights update on each keystroke; count reads 1 of 7 after 'cora' | Manual | P0 |
| TC-FR-FIND-01-02 | FR-FIND-01 | Enter and Shift+Enter cycle matches with wrap | Find active with 7 matches | 1) Press Enter 7 times<br>2) Press Shift+Enter once | Wraps from 7 of 7 to 1 of 7; Shift+Enter moves back to 7 of 7 | Manual | P0 |
| TC-FR-FIND-01-03 | FR-FIND-01 | Esc closes bar and clears highlights | Find active with matches | 1) Press Esc | Bar closes; highlights removed; focus returns to page | Manual | P0 |
| TC-FR-FIND-01-04 | FR-FIND-01 | No matches shows 0 of 0 | Find open on /find.html | 1) Type 'zzzz' | Count reads 0 of 0; no highlight; no error | Manual | P0 |
| TC-FR-FIND-01-05 | FR-FIND-01 | Edge: page with 10,000 matches stays responsive | Fixture /find-big.html with 10000 'cora' | 1) Open find<br>2) Type 'cora'<br>3) Press Enter 20 times | Count shows 10000 total; each Enter under 100 ms; no UI freeze | Manual | P0 |
| TC-FR-FIND-02-01 | FR-FIND-02 | Case-sensitive toggle changes count | Fixture /find.html with 'Lethe' and 'cora' mixed | 1) Open find<br>2) Type 'cora'<br>3) Enable Case-sensitive<br>4) Read count | Count drops to only lowercase matches; toggle state persists during session | Manual | P2 |
| TC-FR-FIND-02-02 | FR-FIND-02 | Toggle off restores case-insensitive count | Case-sensitive on | 1) Disable toggle<br>2) Read count | Count returns to combined total | Manual | P2 |

### DL

| TC ID | FR/NFR ID | Title | Preconditions | Steps | Expected result | Type | Priority |
|---|---|---|---|---|---|---|---|
| TC-FR-DL-01-01 | FR-DL-01 | Link to file downloads to ~/Downloads [SMOKE] | Fixture link to /dl/report.pdf (2 MB) | 1) Click the link<br>2) Wait for completion<br>3) Check ~/Downloads | report.pdf present with matching size and SHA-256 of fixture | Manual | P0 |
| TC-FR-DL-01-02 | FR-DL-01 | Pause and resume a large download | Fixture /dl/big.bin (500 MB) | 1) Click link<br>2) Click Pause at about 20%<br>3) Wait 5 s<br>4) Click Resume | Progress stops on pause; resumes from same byte offset; final SHA-256 matches | Manual | P0 |
| TC-FR-DL-01-03 | FR-DL-01 | Cancel removes partial file | Fixture /dl/big.bin running | 1) Click Cancel<br>2) Check ~/Downloads | Item removed or marked cancelled; partial file deleted | Manual | P0 |
| TC-FR-DL-01-04 | FR-DL-01 | Network drop marks download failed | Fixture /drop cuts connection after 1 MB | 1) Start download of /drop<br>2) Observe state | State moves to failed with Retry offered; no zero-byte file kept as complete | Manual | P0 |
| TC-FR-DL-02-01 | FR-DL-02 | Active download shows progress bar [SMOKE] | One download running | 1) Open Downloads popover | Active section shows progress bar and percent | Manual | P0 |
| TC-FR-DL-02-02 | FR-DL-02 | Show in Finder reveals file | Completed download in list | 1) Click Show in Finder | Finder opens with file selected | Manual | P0 |
| TC-FR-DL-02-03 | FR-DL-02 | Failed download Retry restarts | Failed download from FR-DL-01 network drop | 1) Restore network<br>2) Click Retry | Download restarts and completes; failed entry replaced | Manual | P0 |
| TC-FR-DL-02-04 | FR-DL-02 | Clear removes completed, keeps active | One completed, one active | 1) Click Clear | Completed entry removed; active entry remains | Manual | P0 |
| TC-FR-DL-03-01 | FR-DL-03 | Second download gets numeric suffix | report.pdf already in ~/Downloads | 1) Download /dl/report.pdf again | Saved as report (1).pdf; original file unchanged (checksum equal) | Manual | P0 |
| TC-FR-DL-03-02 | FR-DL-03 | Naming logic (integration) | Download manager test with temp dir | 1) Run cargo test --test downloads name_collision<br>2) Pre-create file.txt, file (1).txt | New file saved as file (2).txt; no existing file overwritten | Auto | P0 |
| TC-FR-DL-03-03 | FR-DL-03 | Edge: 20 duplicates get unique names | Same fixture downloaded 20 times | 1) Download the same file 20 times | 20 unique files; suffixes 1 through 19; no overwrite | Manual | P0 |
| TC-FR-DL-04-01 | FR-DL-04 | Warning shown before opening executable | Fixture /exe/setup.dmg downloaded | 1) Click downloaded setup.dmg in popover | Warning sheet shown before open; no open without confirmation | Manual | P1 |
| TC-FR-DL-04-02 | FR-DL-04 | Quarantine attribute set on download | Completed setup.dmg | 1) Run xattr -p com.apple.quarantine ~/Downloads/setup.dmg | Attribute present and non-empty | Auto | P1 |
| TC-FR-DL-04-03 | FR-DL-04 | Cancel on warning leaves file unopened | Warning sheet open | 1) Click Cancel | File not opened; still in Downloads; no error | Manual | P1 |

### HIS

| TC ID | FR/NFR ID | Title | Preconditions | Steps | Expected result | Type | Priority |
|---|---|---|---|---|---|---|---|
| TC-FR-HIS-01-01 | FR-HIS-01 | Visited page recorded with title, URL, time [SMOKE] | Fresh profile; fixture /ok titled 'OK Page' | 1) Navigate to /ok<br>2) Open History page | Entry shows title 'OK Page', URL, and visit time | Manual | P0 |
| TC-FR-HIS-01-02 | FR-HIS-01 | Private window visits not recorded | Private window open | 1) In private window visit /ok<br>2) Open History in normal window | No entry for /ok | Manual | P0 |
| TC-FR-HIS-01-03 | FR-HIS-01 | Edge: same URL visited 50 times recorded per visit or deduplicated | Fresh profile | 1) Visit /ok 50 times<br>2) Open History | History shows one grouped entry with visit count 50 or 50 entries; no lost visits; no crash | Manual | P0 |
| TC-FR-HIS-01-04 | FR-HIS-01 | History write is atomic (unit/integration) | Integration test with temp profile dir | 1) Run cargo test --test history_store atomic_write<br>2) Simulate crash between temp write and rename | Store opens with previous complete state; no partial JSON | Auto | P0 |
| TC-FR-HIS-02-01 | FR-HIS-02 | Search filters history by title and URL | History with entries for /ok and /ok2 | 1) Open History<br>2) Type 'ok2' | Only /ok2 row shown | Manual | P0 |
| TC-FR-HIS-02-02 | FR-HIS-02 | Groups by Today, Yesterday, and date | Entries from today, yesterday, 10 days ago | 1) Open History | Three group headers: Today, Yesterday, and date label for older entry | Manual | P0 |
| TC-FR-HIS-02-03 | FR-HIS-02 | Remove single entry | History has entry /ok | 1) Click remove on /ok row<br>2) Reopen History | Entry gone; other entries remain; history file reflects removal after restart | Manual | P0 |
| TC-FR-HIS-02-04 | FR-HIS-02 | History store search and grouping (integration) | Store test fixture with 1000 rows | 1) Run cargo test --test history_store query<br>2) Query 'ok' and group by day | Query returns matching rows in newest-first order; grouping counts equal fixture | Auto | P0 |
| TC-FR-HIS-03-01 | FR-HIS-03 | Clear last hour removes only last-hour history | History entries from 2 h ago and 10 min ago | 1) Settings > Privacy & Security > Clear data<br>2) Range Last hour, types History<br>3) Confirm | 10 min entry removed; 2 h entry remains | Manual | P0 |
| TC-FR-HIS-03-02 | FR-HIS-03 | Clear all with cookies removes cookies | Fixture sets cookie cora_test=1 on /cookie | 1) Clear data range All, types Cookies<br>2) Reload /cookie-check | Cookie absent; page reports no cookie | Manual | P0 |
| TC-FR-HIS-03-03 | FR-HIS-03 | Cache-only clear keeps history | History and cache present | 1) Clear range All, types Cache only | History unchanged; cache cleared | Manual | P0 |
| TC-FR-HIS-03-04 | FR-HIS-03 | Cancelling the question deletes nothing | History present | 1) Press Clear data<br>2) Click Cancel | No data removed | Manual | P0 |
| TC-FR-HIS-03-05 | FR-HIS-03 | Clear with no types selected is blocked | Dialog open | 1) Uncheck all types<br>2) Observe Clear button | Clear disabled or shows validation; no deletion | Manual | P0 |
| TC-FR-HIS-04-01 | FR-HIS-04 | Cmd+Y opens History | Any tab open | 1) Press Cmd+Y | History page opens in new tab or view | Manual | P2 |
| TC-FR-HIS-04-02 | FR-HIS-04 | Cmd+Y twice does not open duplicate History | History open | 1) Press Cmd+Y again | Existing History tab focused; no second History tab | Manual | P2 |
| TC-FR-HIS-03-06 | FR-HIS-03 | Page defaults | History present | 1) Open the browsing data page | Range 7 days; history, cookies, cache on; saved passwords off | Auto (`m3_m4_verify`) + manual | P0 |
| TC-FR-HIS-03-07 | FR-HIS-03 | Saved passwords switch removes all saved passwords | One saved login; dialog open | 1) Tick Saved passwords<br>2) Choose Last hour and confirm<br>3) Open Passwords | A note says all saved passwords are removed whatever the range; the login is gone | Manual | P0 |
| TC-FR-HIS-03-08 | FR-HIS-03 | One site's data is listed and removed | A site that stored data | 1) Open the browsing data page<br>2) Press Remove on that site | The site was listed with its kinds of data; after removing, its data is gone and other sites keep theirs | Auto (`privacy_verify`) + manual | P0 |

### BKM

| TC ID | FR/NFR ID | Title | Preconditions | Steps | Expected result | Type | Priority |
|---|---|---|---|---|---|---|---|
| TC-FR-BKM-01-01 | FR-BKM-01 | Cmd+D adds bookmark with name and folder [SMOKE] | Page /ok open | 1) Press Cmd+D<br>2) Set name 'Ok test'<br>3) Choose folder Work<br>4) Click Save | Bookmark saved with name and folder; star icon filled | Manual | P0 |
| TC-FR-BKM-01-02 | FR-BKM-01 | Cancel discards bookmark | Popover open | 1) Edit name<br>2) Click Cancel<br>3) Check bookmarks | No bookmark created or changed | Manual | P0 |
| TC-FR-BKM-01-03 | FR-BKM-01 | Remove deletes existing bookmark | Bookmark for /ok exists | 1) Cmd+D on /ok<br>2) Click Remove | Bookmark deleted; star unfilled | Manual | P0 |
| TC-FR-BKM-01-04 | FR-BKM-01 | Empty name rejected | Popover open | 1) Clear name<br>2) Click Save | Save disabled or validation message; no bookmark stored | Manual | P0 |
| TC-FR-BKM-01-05 | FR-BKM-01 | Bookmark file write atomic (integration) | Temp profile dir | 1) Run cargo test --test bookmarks_store atomic<br>2) Simulate failure during write | Previous bookmark file intact; no truncated file | Auto | P0 |
| TC-FR-BKM-01-06 | FR-BKM-01 | Last folder offered again | Nested folders | 1) Cmd+D, save into a subfolder<br>2) Cmd+D on another page | The same subfolder is preselected | Manual | P1 |
| TC-FR-BKM-02-01 | FR-BKM-02 | Folder list shows counts | Folders Work (3), Read (1) | 1) Open Bookmarks | Folder list shows Work 3 and Read 1 | Manual | P1 |
| TC-FR-BKM-02-02 | FR-BKM-02 | Search filters rows | Bookmarks include 'Lethe docs' | 1) Type 'cora' in search | Only matching rows shown across folders | Manual | P1 |
| TC-FR-BKM-02-03 | FR-BKM-02 | Edit name and delete row | Bookmark row present | 1) Edit name to 'Renamed'<br>2) Delete a different row | Name updated; deleted row gone; counts update | Manual | P1 |
| TC-FR-BKM-02-04 | FR-BKM-02 | Edge: folder with 2000 bookmarks scrolls and searches | Fixture import of 2000 bookmarks | 1) Open folder<br>2) Scroll to end<br>3) Search 'bm-1999' | Scroll smooth; search returns single row | Manual | P1 |
| TC-FR-BKM-02-05 | FR-BKM-02 | Sidebar button opens Bookmarks | Sidebar open | 1) Click the bookmark icon at the bottom of the sidebar | Bookmarks page opens | Auto (layout, `m3_m4_verify`) + manual | P1 |
| TC-FR-BKM-02-06 | FR-BKM-02 | Nested folder list | Folders four levels deep | 1) Open Bookmarks<br>2) Select the top folder | Folders are indented by level; counts include subfolders; all their bookmarks are listed | Manual | P1 |
| TC-FR-BKM-03-01 | FR-BKM-03 | Import from Chrome bookmark file | Chrome Bookmarks JSON fixture in profile location | 1) Bookmarks > Import from…<br>2) Choose Chrome | Bookmarks imported with folders preserved; count matches fixture | Manual | P2 |
| TC-FR-BKM-03-02 | FR-BKM-03 | Import from Safari bookmarks plist | Safari fixture Bookmarks.plist | 1) Import Safari fixture | Bookmarks imported; count matches fixture | Manual | P2 |
| TC-FR-BKM-03-03 | FR-BKM-03 | Import with malformed file fails safely | Truncated JSON fixture | 1) Import truncated fixture | Error toast shown; no partial import; app stable | Manual | P2 |
| TC-FR-BKM-03-04 | FR-BKM-03 | Import parser (unit) | Unit test module importers | 1) Run cargo test importers<br>2) Feed Chrome, Safari fixtures and malformed input | Valid inputs parsed to expected counts; malformed returns Err, no panic | Auto | P2 |
| TC-FR-BKM-03-05 | FR-BKM-03 | History only when ticked | Chrome profile with history | 1) Import without ticking<br>2) Tick "Also import history" and import again | First: no history added. Second: addresses of the last 90 days appear in History; importing again adds none | Manual | P2 |
| TC-FR-BKM-03-06 | FR-BKM-03 | Every profile, each address once | Chromium browser with two profiles sharing an address | 1) Import it | All addresses of both profiles, none twice | Auto (unit) | P2 |
| TC-FR-BKM-03-07 | FR-BKM-03 | Import from a bookmarks file | HTML file exported by any browser | 1) Import from… > Bookmarks file<br>2) Pick the file<br>3) Repeat and cancel | Bookmarks added with folders; cancel changes nothing and shows no error | Manual | P2 |
| TC-FR-BKM-03-08 | FR-BKM-03 | Import keeps nesting | Fixture with folders four levels deep and one loose bookmark | 1) Import it | Same tree; the loose bookmark is at the top level | Auto (unit) | P1 |
| TC-FR-BKM-03-09 | FR-BKM-03 | Restore folder structure | Bookmarks saved flat by an older build | 1) Import from… > Restore folder structure from the same browser<br>2) Repeat | Bookmarks move into the source's folders, none duplicated, no empty folders left; the second run says the folders already match | Manual | P2 |
| TC-FR-BKM-04-01 | FR-BKM-04 | Section and folders remember their state | Nested bookmarks | 1) Open Bookmarks in the sidebar and two folders<br>2) Quit and reopen Lethe | The section and the same folders are open | Manual | P1 |
| TC-FR-BKM-04-02 | FR-BKM-04 | Click opens or reuses a tab | Tree open | 1) Click a bookmark<br>2) Cmd+click another<br>3) Click the first again | A new tab; then a background tab; then the first tab is shown without a duplicate | Manual | P1 |
| TC-FR-BKM-04-03 | FR-BKM-04 | Folder actions | Tree open | 1) Right-click a folder > New bookmark folder, type a name, Enter<br>2) Rename, then Esc<br>3) Delete a folder with content | Folder created; Esc keeps the old name; delete asks with the item count and removes the content | Manual | P1 |
| TC-FR-BKM-04-04 | FR-BKM-04 | Drag to move | Nested folders | 1) Drag a bookmark onto a folder<br>2) Drag a folder onto its own subfolder | The bookmark moves; the folder drop is refused | Auto (unit, store) + manual | P1 |
| TC-FR-BKM-04-05 | FR-BKM-04 | Drag a tab to bookmark it | One page open, a folder in the tree | 1) Drag the tab onto the folder | Bookmark saved in that folder | Manual | P2 |
| TC-FR-BKM-05-01 | FR-BKM-05 | Choice of where to import | A browser with two or more profiles | 1) Import from… that browser | "This profile" is selected; "Separate profiles" lists each one with its count and new or existing | Manual | P2 |
| TC-FR-BKM-05-02 | FR-BKM-05 | One profile each | Same | 1) Choose Separate profiles, Import<br>2) Switch to one of them | Each Lethe profile has its own folders and bookmarks; the profile in use is unchanged and not switched | Manual | P2 |
| TC-FR-BKM-05-03 | FR-BKM-05 | Same name merges | Lethe profile "work", browser profile "Work" | 1) Import into separate profiles | The row says existing profile; no second profile is made | Auto (unit) + manual | P2 |
| TC-FR-BKM-05-04 | FR-BKM-05 | Running it again | After TC-FR-BKM-05-02 | 1) Import again | Nothing duplicated; the notice says it is already up to date | Manual | P2 |
| TC-FR-BKM-05-05 | FR-BKM-05 | Profile with history only | A browser profile without bookmarks | 1) Look at its row<br>2) Tick Also import history | The row is off until history is ticked; then it can be brought | Manual | P2 |
| TC-FR-BKM-05-06 | FR-BKM-05 | Remove empty folders | Folders with nothing at any depth | 1) Remove empty folders…, Cancel<br>2) Again, Remove | Cancel keeps them; Remove deletes only those, keeps bookmarks and the default folder, and the button goes away | Auto (unit) + manual | P2 |

### SEC

| TC ID | FR/NFR ID | Title | Preconditions | Steps | Expected result | Type | Priority |
|---|---|---|---|---|---|---|---|
| TC-FR-SEC-01-01 | FR-SEC-01 | Site info shows secure connection and cert details | Fixture https 8444 trusted CA | 1) Click lock icon<br>2) Read popover<br>3) Show fingerprint, Copy | Secure connection; issued to, issued by, valid from, valid until; fingerprint equals `openssl x509 -fingerprint -sha256`; cookie count | Manual | P0 |
| TC-FR-SEC-01-02 | FR-SEC-01 | HTTP site info says not secure | Fixture http 8080 | 1) Click icon<br>2) Read popover | Shows Not secure; no certificate section | Manual | P0 |
| TC-FR-SEC-01-03 | FR-SEC-01 | Site settings link opens per-site permissions | Site info open | 1) Click Site settings | Per-site settings view opens for this host | Manual | P0 |
| TC-FR-SEC-02-01 | FR-SEC-02 | Set camera to block for a site | Site with camera request | 1) Open Site settings<br>2) Set Camera Block | Setting saved; subsequent camera request denied without prompt | Manual | P1 |
| TC-FR-SEC-02-02 | FR-SEC-02 | Setting persists across restart and can be revoked | Permission set to Allow | 1) Quit<br>2) Relaunch<br>3) Open Site settings<br>4) Set Ask | Allow persisted before revoke; revoke applies to next request | Manual | P1 |
| TC-FR-SEC-02-03 | FR-SEC-02 | Permissions are per-site, not global | Two sites; site A Block, site B Ask | 1) Trigger microphone request on site B | Prompt shown for site B; site A setting unchanged | Manual | P1 |
| TC-FR-SEC-03-01 | FR-SEC-03 | A new site asks and Allow is remembered | Fixture getUserMedia with camera and microphone | 1) Request both<br>2) Click Allow<br>3) Reload and request again | One prompt naming both; page gets the stream; second request has no prompt; a different site asks again | Manual | P1 |
| TC-FR-SEC-03-02 | FR-SEC-03 | Block denies request | Prompt open | 1) Click Block | Page receives NotAllowedError; site set to Block | Manual | P1 |
| TC-FR-SEC-03-03 | FR-SEC-03 | Dismiss leaves permission unset | Prompt open | 1) Press Esc or Dismiss | Request denied for this time only; next request prompts again | Manual | P1 |
| TC-FR-SEC-03-04 | FR-SEC-03 | Permission denied at macOS level | System Settings camera permission for Lethe off | 1) Request camera | Explanatory message with link to System Settings; no crash | Manual | P1 |
| TC-FR-SEC-04-01 | FR-SEC-04 | Tracker blocking default on | Fresh profile; fixture page loading tracker host | 1) Load page<br>2) Check blocked-count indicator or console | Tracker request blocked; default setting shows On | Manual | P1 |
| TC-FR-SEC-04-02 | FR-SEC-04 | Per-site toggle disables blocking for site | Blocking on; site fixture | 1) Open Site info<br>2) Turn blocking off for site<br>3) Reload | Tracker request allowed for that site only | Manual | P1 |
| TC-FR-SEC-04-03 | FR-SEC-04 | Blocking rules match URLs (unit) | Unit test module content_blocking | 1) Run cargo test blocklist<br>2) Match tracker.example and ok.example, with subdomain and path variants | tracker.example and sub.tracker.example match; ok.example does not | Auto | P1 |
| TC-FR-SEC-05-01 | FR-SEC-05 | Certificate error shows interstitial with Go back primary [SMOKE] | Fixture https 8443 self-signed | 1) Open https://127.0.0.1:8443/ | Interstitial shown; Go back is primary button; Advanced is ghost button | Manual | P0 |
| TC-FR-SEC-05-02 | FR-SEC-05 | Go back returns to previous page | Prior page /ok then 8443 navigation | 1) Click Go back | Previous page /ok shown; 8443 not loaded | Manual | P0 |
| TC-FR-SEC-05-03 | FR-SEC-05 | Advanced proceeds only after explicit confirm | Interstitial shown | 1) Click Advanced<br>2) Click Proceed | Page loads; address bar shows warning; not silently bypassed | Manual | P0 |
| TC-FR-SEC-05-04 | FR-SEC-05 | Expired certificate on badssl | External: https://expired.badssl.com (external dependency) | 1) Navigate to https://expired.badssl.com/ | Interstitial shown; no page content | Manual | P0 |
| TC-FR-SEC-05-05 | FR-SEC-05 | Certificate page shows the real code | Fixture https 8443 self-signed | 1) Open https://127.0.0.1:8443/ | Certificate issuer "Not trusted", Certificate name "127.0.0.1" (or the fixture's name), the NSURLErrorDomain code received; no ERR_ names (rows also checked by `m1_verify` FR-SEC-05-rows) | Manual | P0 |
| TC-FR-SEC-06-01 | FR-SEC-06 | Private window shows distinct banner [SMOKE] | No private window open | 1) Choose File > New Private Window<br>2) Inspect window | Distinct private banner visible | Manual | P1 |
| TC-FR-SEC-06-02 | FR-SEC-06 | Cookies set in private window are not persisted | Private window; fixture /cookie sets cookie | 1) Load /cookie<br>2) Close private window<br>3) Open new private window<br>4) Load /cookie-check | Cookie absent in new private window and in normal window | Manual | P1 |
| TC-FR-SEC-06-03 | FR-SEC-06 | Closing private window wipes history and downloads list | Private window with visit and download | 1) Visit /ok and download file<br>2) Close window<br>3) Check History and Downloads in normal window | No entries from private window; download file may exist on disk but not in history | Manual | P1 |
| TC-FR-SEC-06-04 | FR-SEC-06 | Private storage leaves no trace on disk | Private window visit to /ok; scratch profile dir | 1) Visit /ok<br>2) Close window<br>3) Run grep -r 127.0.0.1:8444 on profile dir | No matches for the visited URL under the profile directory | Auto | P1 |
| TC-FR-SEC-07-01 | FR-SEC-07 | Saved password autofills | Saved login for the 127.0.0.1:8444 fixture | 1) Open /login<br>2) Focus username field<br>3) Confirm identity | Autofill offered; filled only after confirmation | Manual | P2 |
| TC-FR-SEC-07-02 | FR-SEC-07 | Password not saved without consent | Login fixture; no saved login | 1) Submit credentials<br>2) Choose Not now | Nothing saved | Manual | P2 |
| TC-FR-SEC-07-03 | FR-SEC-07 | Locked secure storage denies autofill | Secure storage locked | 1) Focus username field | Autofill not offered; no crash | Manual | P2 |
| TC-FR-SEC-07-04 | FR-SEC-07 | Manage saved logins | One saved login | 1) Open password manager<br>2) Search<br>3) Edit<br>4) Delete and confirm | Changes persist; deleted login gone | Manual | P2 |
| TC-FR-SEC-07-05 | FR-SEC-07 | Reveal needs confirmation | One saved login | 1) Click Show<br>2) Cancel the identity prompt | Password stays hidden; nothing in logs | Manual | P2 |
| TC-FR-SEC-07-06 | FR-SEC-07 | No save offer in a private window or after Never | Login fixture | 1) Submit in a private window<br>2) In a normal window choose Never<br>3) Submit again | No offer in either case; the site is listed under Never saved and can be removed | Manual | P2 |
| TC-FR-SEC-07-07 | FR-SEC-07 | Passwords stay within their profile | Two profiles; a login saved in the first | 1) Switch to the second profile<br>2) Open Passwords and the login fixture | The login is not listed or offered | Manual | P2 |
| TC-FR-SEC-08-01 | FR-SEC-08 | Off by default, nothing sent | Fresh profile; network monitor | 1) Trigger a test crash | No report leaves the machine | Manual | P1 |
| TC-FR-SEC-08-02 | FR-SEC-08 | Report by email after opt-in | Switch on; mail app set up with a test account | 1) Trigger a test crash<br>2) Relaunch and choose to send the report | A mail draft opens, addressed to the project, with the report attached; nothing is sent until the user sends it; the report has no page address, form data or credentials | Manual | P1 |

### MENU

| TC ID | FR/NFR ID | Title | Preconditions | Steps | Expected result | Type | Priority |
|---|---|---|---|---|---|---|---|
| TC-FR-MENU-01-01 | FR-MENU-01 | Page actions menu lists items with shortcuts | Page loaded | 1) Click ... button<br>2) Read menu | Items shown: Zoom In, Zoom Out, Reset Zoom, Print, Save, View Source with shortcut hints | Manual | P1 |
| TC-FR-MENU-01-02 | FR-MENU-01 | View Source opens source of page | Page /ok | 1) Choose View Source | Source text for /ok shown | Manual | P1 |
| TC-FR-MENU-01-03 | FR-MENU-01 | Print item opens print dialog | Page loaded | 1) Choose Print | macOS print dialog opens; Cancel returns to page | Manual | P1 |
| TC-FR-MENU-02-01 | FR-MENU-02 | Copy as Markdown link | Page titled 'OK Page' at /ok | 1) Open Share menu<br>2) Choose Copy as Markdown link<br>3) Paste in text editor | Clipboard contains [OK Page](https://127.0.0.1:8444/ok) | Manual | P1 |
| TC-FR-MENU-02-02 | FR-MENU-02 | Copy link copies raw URL | Page /ok | 1) Share > Copy link<br>2) Paste | Clipboard equals current URL exactly | Manual | P1 |
| TC-FR-MENU-02-03 | FR-MENU-02 | QR code shows scannable code for URL | Page /ok | 1) Share > QR code<br>2) Decode with phone camera | Decoded text equals current URL | Manual | P1 |
| TC-FR-MENU-02-04 | FR-MENU-02 | AirDrop, Mail, Messages open system share sheet | Page /ok | 1) Choose Mail | Mail compose opens with URL; nothing sent automatically | Manual | P1 |
| TC-FR-MENU-03-01 | FR-MENU-03 | Success toast auto-dismisses | Action producing success toast (copy link) | 1) Copy link<br>2) Wait 5 s | Toast appears and dismisses automatically; error toasts do not auto-dismiss | Manual | P1 |
| TC-FR-MENU-03-02 | FR-MENU-03 | Error toast stays until dismissed | Trigger error (download failure) | 1) Trigger error toast<br>2) Wait 10 s<br>3) Click close | Error toast persists; closes on click | Manual | P1 |
| TC-FR-MENU-03-03 | FR-MENU-03 | Update banner appears only when update available | Update check mocked (opt-in, NFR-SEC-02) | 1) Enable update check<br>2) Serve newer version fixture | Banner shown with version; dismiss hides it until next version | Manual | P1 |
| TC-FR-MENU-03-04 | FR-MENU-03 | Banner with the sidebar hidden | Newer release known | 1) Hide the sidebar | A strip under the toolbar names the release; the page starts below it; dismiss removes the strip | Manual | P1 |
| TC-FR-MENU-04-01 | FR-MENU-04 | Zoom in persists per site | Page /ok at 100% | 1) Press Cmd+=<br>2) Quit<br>3) Relaunch<br>4) Open /ok | Zoom 110% persisted and applied to /ok | Manual | P1 |
| TC-FR-MENU-04-02 | FR-MENU-04 | Cmd+0 resets zoom | Page zoomed 150% | 1) Press Cmd+0 | Zoom returns to 100%; stored value cleared | Manual | P1 |
| TC-FR-MENU-04-03 | FR-MENU-04 | Zoom does not affect other sites | Zoom set on site A | 1) Open site B | Site B at 100% | Manual | P1 |
| TC-FR-MENU-04-04 | FR-MENU-04 | Zoom clamp at min and max | Page open | 1) Press Cmd+- 15 times<br>2) Press Cmd+= 25 times | Zoom stops at 25% minimum and 300% maximum | Manual | P1 |
| TC-FR-MENU-05-01 | FR-MENU-05 | Menu bar contains all shortcuts from spec | App running | 1) Open each top-level menu<br>2) compare against Settings > Shortcuts list (FR-SET-06) | All listed shortcuts present with matching key equivalents | Manual | P0 |
| TC-FR-MENU-05-02 | FR-MENU-05 | Menu items enabled state follows context | No history entries; no tab selection | 1) Open History menu | Items enable and disable correctly per state; no grey-out errors | Manual | P0 |
| TC-FR-MENU-05-03 | FR-MENU-05 | Keyboard-only access to menu bar | App running | 1) Press Ctrl+F2 (macOS menu focus)<br>2) Arrow through menus<br>3) Enter | Each menu reachable by keyboard; actions run | Manual | P0 |
| TC-FR-MENU-06-01 | FR-MENU-06 | Native controls in every window type | Normal, new, private and Settings windows | 1) Click minimize and restore from Dock<br>2) Open and exit full screen with the green button<br>3) Close the test window | System actions affect only the target window and use standard macOS behavior | Manual | P0 |
| TC-FR-MENU-06-02 | FR-MENU-06 | Window shortcuts and tab shortcut stay distinct | App with two windows and two tabs in one window | 1) Inspect native menu key equivalents<br>2) Run Cmd+M, Ctrl+Cmd+F and Cmd+Shift+W<br>3) Run Cmd+W on a tab and Cmd+Q from a fresh session | Minimize, full screen, close window, close tab and quit each perform the matching action | Manual | P0 |
| TC-FR-MENU-06-03 | FR-MENU-06 | Empty drag strip follows macOS | Sidebar open, collapsed and peek; test system title-bar double-click settings | 1) Drag empty strip and check window moves<br>2) Double-click empty strip with each selected system behavior<br>3) Click adjacent toolbar controls | Move and double-click use system behavior; adjacent controls still work | Manual | P0 |
| TC-FR-MENU-06-04 | FR-MENU-06 | N/A (B-17 decided 2026-12-10: closing the last window quits Lethe, so there is no Dock reopen to test). Not run; not a failure | Kay has approved B-17; temporary regular profile with multiple tabs and a pin | 1) Close last window<br>2) Click Lethe in Dock<br>3) Quit with Cmd+Q | App stays running without windows; Dock restores tabs, pin and active tab; Cmd+Q quits | N/A | P0 |

### SET

| TC ID | FR/NFR ID | Title | Preconditions | Steps | Expected result | Type | Priority |
|---|---|---|---|---|---|---|---|
| TC-FR-SET-01-01 | FR-SET-01 | Settings window shows all nav sections [SMOKE] | App running | 1) Choose Lethe > Settings<br>2) Read sidebar nav | Sections present in order: General, Appearance, Privacy & Security, Search, Sidebar & Tabs, Performance (after FR-SET-09), Shortcuts, Profiles, Downloads, Extensions (Soon), About | Manual | P0 |
| TC-FR-SET-01-02 | FR-SET-01 | Each section opens without error | Settings open | 1) Click each nav item | Each view loads; no blank panel or error | Manual | P0 |
| TC-FR-SET-01-03 | FR-SET-01 | Extensions section marked Soon and not actionable | Settings open | 1) Click Extensions | Label Soon; controls disabled | Manual | P0 |
| TC-FR-SET-02-01 | FR-SET-02 | Default browser button sets Lethe as default | Another default browser set | 1) Settings > General<br>2) Click Set as default | macOS confirmation prompt appears; accepted sets Lethe default | Manual | P0 |
| TC-FR-SET-02-02 | FR-SET-02 | Startup behavior and home page persist | Settings General | 1) Set startup to Open home page<br>2) Set home to /ok<br>3) Quit<br>4) Relaunch | App opens /ok on launch | Manual | P0 |
| TC-FR-SET-02-03 | FR-SET-02 | Invalid home page rejected | Settings General | 1) Enter 'ht!tp:/bad' as home | Validation message; previous value kept | Manual | P0 |
| TC-FR-SET-02-04 | FR-SET-02 | Spell checking off applies to pages | Settings General; page with a text input | 1) Turn spell checking off<br>2) Type a misspelled word in the page input | No spelling underline; on again after re-enabling | Auto (`tab_prefs_verify`) + manual | P0 |
| TC-FR-SET-02-05 | FR-SET-02 | Link opens Lethe from closed | Lethe default, not running | 1) Click a link in another app | Lethe starts with the link in a tab | Manual | P0 |
| TC-FR-SET-02-06 | FR-SET-02 | HTML file from Finder | HTML file with an image beside it and one outside its folder | 1) Open the file with Lethe<br>2) Quit and reopen | Page shown; image beside it loads, the other does not; tab is restored | Manual | P0 |
| TC-FR-SET-03-01 | FR-SET-03 | Dark-only note shown and no accent selector | Settings > Appearance | 1) Open Appearance | Note states dark only; no accent color control present | Manual | P1 |
| TC-FR-SET-03-02 | FR-SET-03 | Density persists | Settings > Appearance | 1) Set density Compact<br>2) Quit<br>3) Relaunch | Density stays Compact | Manual | P1 |
| TC-FR-SET-04-01 | FR-SET-04 | Choose default search engine | Settings > Search lists engines | 1) Select DuckDuckGo<br>2) Type query in address bar | Query goes to DuckDuckGo | Manual | P0 |
| TC-FR-SET-04-02 | FR-SET-04 | Add custom engine with %s placeholder | Settings > Search | 1) Add 'Test' with https://example.test/?q=%s<br>2) Set default<br>3) Search 'abc' | Navigates to https://example.test/?q=abc | Manual | P0 |
| TC-FR-SET-04-03 | FR-SET-04 | Custom engine without placeholder rejected | Settings > Search | 1) Add engine URL https://example.test/ with no %s | Validation error; not saved | Manual | P0 |
| TC-FR-SET-05-01 | FR-SET-05 | Closing the active tab selects the chosen neighbor | Setting: select tab above | 1) Choose it<br>2) Close a middle tab | Tab above activated | Auto (unit test) + manual | P1 |
| TC-FR-SET-05-02 | FR-SET-05 | Auto-hide sidebar setting applied on launch | Setting auto-hide on | 1) Enable auto-hide<br>2) Relaunch | Sidebar starts collapsed | Manual | P1 |
| TC-FR-SET-05-03 | FR-SET-05 | Links from a pinned tab keep the pinned page | Pinned tab; switch on | 1) Click a link to another site<br>2) Click a link on the same site | Other site opens in a new tab; same site opens in place | Auto (`tab_prefs_verify`) + manual | P1 |
| TC-FR-SET-06-01 | FR-SET-06 | Shortcut list shows all bindings | Settings > Shortcuts | 1) Open Shortcuts | List includes Cmd+T, Cmd+W, Cmd+L, Cmd+K, Cmd+F, Cmd+S (sidebar), Cmd+Y, Cmd+D with actions (Cmd+Shift+S = Save page) | Manual | P1 |
| TC-FR-SET-06-02 | FR-SET-06 | Shortcut list matches menu bar | Menu bar and Shortcuts view open | 1) Compare each entry | No mismatched keys between list and menu | Manual | P1 |
| TC-FR-SET-07-01 | FR-SET-07 | About shows logo, version, and update check | Settings > About | 1) Open About<br>2) Click Check for updates | Logo visible; version string shown; check runs only after click | Manual | P1 |
| TC-FR-SET-07-02 | FR-SET-07 | Update check fails offline with error toast | Network disabled | 1) Click Check for updates | Error toast; app stable; no retry loop | Manual | P1 |
| TC-FR-SET-08-01 | FR-SET-08 | Settings file written and reloaded | Fresh profile | 1) Change search engine<br>2) Quit<br>3) Inspect settings file<br>4) Relaunch | Settings file contains new value and schema version key; value survives restart | Manual | P0 |
| TC-FR-SET-08-02 | FR-SET-08 | Schema version migration (unit) | Unit test module settings | 1) Run cargo test settings_migrate<br>2) Load v0 fixture | Migrated to current schema with defaults for new keys; unknown keys preserved | Auto | P0 |
| TC-FR-SET-08-03 | FR-SET-08 | Corrupt settings file falls back to defaults | Settings file contains 'not json' | 1) Launch Lethe | Defaults applied; corrupt file backed up; no crash | Manual | P0 |
| TC-FR-SET-09-01 | FR-SET-09 | Performance section visible | Settings open | 1) Open Performance | Defaults: sleep on, 30 min, localhost awake | Auto (m3_m4_verify) + Manual | P0 |
| TC-FR-SET-09-02 | FR-SET-09 | Values persist | Settings open | 1) Change delay<br>2) Relaunch | Value kept | Auto (unit) + Manual | P0 |
| TC-FR-SET-09-03 | FR-SET-09 | Open task manager | Performance section | 1) Click Open | Task manager appears | Manual | P0 |
| TC-FR-SET-10-01 | FR-SET-10 | New profile starts empty | Signed in on a test site | 1) Create profile<br>2) Open same site | Not signed in; no shared history | Manual | P1 |
| TC-FR-SET-10-02 | FR-SET-10 | Switch back keeps data | Two profiles | 1) Switch back | Original session intact | Manual | P1 |
| TC-FR-SET-10-03 | FR-SET-10 | Delete needs confirmation | Two profiles | 1) Delete, cancel<br>2) Delete, confirm | Cancel keeps data; confirm removes only that profile | Manual | P1 |
| TC-FR-SET-10-04 | FR-SET-10 | Switch without opening Settings | Two profiles | 1) Click the footer chip<br>2) Pick the other profile<br>3) Repeat from the Profiles menu in the menu bar | Chip shows the active name and avatar; both paths restart Lethe into the chosen profile; Manage profiles opens Settings > Profiles | Manual | P1 |
| TC-FR-SET-11-01 | FR-SET-11 | Change download folder | Settings Downloads | 1) Choose folder<br>2) Download file | File saved there | Manual | P1 |
| TC-FR-SET-11-02 | FR-SET-11 | Ask each time | Option on | 1) Download file | Save dialog shown | Manual | P1 |
| TC-FR-SET-12-01 | FR-SET-12 | Export data | Bookmarks exist | 1) Export | Bookmarks HTML and settings written; no passwords or cookies | Manual | P2 |
| TC-FR-SET-12-02 | FR-SET-12 | Import backup | Exported files | 1) Import on fresh profile | Bookmarks and settings restored | Manual | P2 |
| TC-FR-SET-13-01 | FR-SET-13 | Open-source entries shown | Settings About | 1) Open About | Source code, Report a bug, Contribute, platforms listed | Manual | P1 |
| TC-FR-SET-13-02 | FR-SET-13 | No network before click | Network monitor on | 1) Open About | No request until a link is clicked | Manual | P1 |
| TC-FR-SET-13-03 | FR-SET-13 | License notices readable in the app | Settings About | 1) Open About<br>2) Open source licenses > Read | The notices appear in a scrollable box (Lucide icons, SQLite, Rust crates); Hide closes it | Manual | P1 |
| TC-FR-SET-04-05 | FR-SET-04 | Google is the default engine | Fresh profile | 1) Type words in address bar<br>2) Press Enter | Search opens on Google | Manual | P0 |
| TC-FR-SET-07-03 | FR-SET-07 | Architecture shown | Settings About | 1) Read info rows | Rust, Wry, WebKit (WKWebView) listed; no Chromium | Manual | P1 |
| TC-FR-SET-14-01 | FR-SET-14 | Address bar always in the header | Settings Appearance; old settings.toml with address_bar_position = "sidebar" | 1) Open Appearance<br>2) Relaunch | No position control; header toolbar shown and kept | Manual | P1 |
| TC-FR-SET-14-02 | FR-SET-14 | Show full URL off | Page with query | 1) Turn off Show full URL | Shortened address shown; full URL on focus | Manual | P1 |

### ONB

| TC ID | FR/NFR ID | Title | Preconditions | Steps | Expected result | Type | Priority |
|---|---|---|---|---|---|---|---|
| TC-FR-ONB-01-01 | FR-ONB-01 | First-run flow shows Welcome, Import, Search and Default, Privacy | Fresh profile | 1) Launch<br>2) Step through pages 1 to 4 | Four steps appear in order; Back works from steps 3 and 4; crash reports switch is off on step 4 | Manual | P1 |
| TC-FR-ONB-01-02 | FR-ONB-01 | Onboarding is skippable | Fresh profile | 1) Click Skip on Welcome | Main window opens; onboarding not shown again | Manual | P1 |
| TC-FR-ONB-01-03 | FR-ONB-01 | Onboarding does not reappear after completion | Onboarding completed | 1) Quit<br>2) Relaunch | Main window opens directly | Manual | P1 |
| TC-FR-ONB-02-01 | FR-ONB-02 | Progress shown | Large import source | 1) Start import | A progress state names the source browser (bookmarks only) | Manual | P1 |
| TC-FR-ONB-02-02 | FR-ONB-02 | Success summary | Valid source | 1) Finish import | The number of imported bookmarks is shown | Manual | P1 |
| TC-FR-ONB-02-03 | FR-ONB-02 | Failure offers retry or skip | One item access denied | 1) Import | Failed item named; Try again and Skip work; source unchanged | Manual | P1 |

### ADV

| TC ID | FR/NFR ID | Title | Preconditions | Steps | Expected result | Type | Priority |
|---|---|---|---|---|---|---|---|
| TC-FR-ADV-01-01 | FR-ADV-01 | Split view shows two pages side by side | Two tabs with /ok and /ok2 | 1) Choose Split view with second tab | Two panes visible; both pages load | Manual | P1 |
| TC-FR-ADV-01-02 | FR-ADV-01 | Divider drag resizes panes | Split view active | 1) Drag divider 200 px left | Left pane narrower; right pane wider; content reflows | Manual | P1 |
| TC-FR-ADV-01-03 | FR-ADV-01 | Focus ring on active pane | Split view active | 1) Click right pane<br>2) Observe focus ring | Focus ring on right pane only | Manual | P1 |
| TC-FR-ADV-01-04 | FR-ADV-01 | Panes keep a minimum width | Split view active | 1) Drag divider fully to the left, then right | Neither pane gets narrower than 320 pt | Manual | P1 |
| TC-FR-ADV-01-05 | FR-ADV-01 | Double click and menu resize | Split view active, uneven | 1) Double click the divider<br>2) View > Split: Widen Left Pane | Panes become equal, then the left one wider | Manual | P1 |
| TC-FR-ADV-01-06 | FR-ADV-01 | Click focuses the pane | Split view active | 1) Click inside the right page<br>2) Read the address bar | Outline and address follow the clicked pane, also with the sidebar hidden | Manual | P1 |
| TC-FR-ADV-01-07 | FR-ADV-01 | Narrow window | Window 900 pt wide, sidebar open | 1) Toggle split view | A message says the window is too narrow; one page stays | Manual | P1 |
| TC-FR-ADV-02-01 | FR-ADV-02 | N/A (dropped): panel hidden in MVP build | MVP build (A5 closed: AI dropped) | 1) Look for AI assistant entry in menus and settings | No AI panel entry available; no network calls to AI provider | N/A | N/A (dropped) |
| TC-FR-ADV-02-02 | FR-ADV-02 | N/A (dropped): provider call not made without opt-in | Panel enabled build; no provider configured | 1) Open AI panel<br>2) Observe network | No outbound AI request before user configures provider | N/A | N/A (dropped) |
| TC-FR-ADV-03-01 | FR-ADV-03 | Picture-in-picture for playing video | Fixture /video.html playing | 1) Trigger PiP from video context menu | Floating PiP window shows video; main tab keeps playing | Manual | P1 |
| TC-FR-ADV-03-02 | FR-ADV-03 | PiP closes when video tab closed | PiP active | 1) Close source tab | PiP window closes | Manual | P1 |
| TC-FR-ADV-03-03 | FR-ADV-03 | PiP on non-video page is unavailable | Page /ok with no video | 1) Open context menu | PiP item absent or disabled | Manual | P1 |
| TC-FR-ADV-04-01 | FR-ADV-04 | New tab page shows clock, greeting, search, six tiles | Cmd+T | 1) Open new tab | Clock, greeting, search field, six favorite tiles visible | Manual | P1 |
| TC-FR-ADV-04-02 | FR-ADV-04 | Search field submits to default engine | New tab page | 1) Type 'cora'<br>2) Press Enter | Navigates to default engine search | Manual | P1 |
| TC-FR-ADV-04-03 | FR-ADV-04 | Edit favorite tile | New tab page | 1) Edit tile 3 to https://127.0.0.1:8444/ok<br>2) Click tile | Tile updated and opens fixture page | Manual | P1 |
| TC-FR-ADV-04-04 | FR-ADV-04 | Invalid favorite URL rejected | Edit tile dialog | 1) Enter 'not a url'<br>2) Save | Validation message; tile unchanged | Manual | P1 |

### ERR

| TC ID | FR/NFR ID | Title | Preconditions | Steps | Expected result | Type | Priority |
|---|---|---|---|---|---|---|---|
| TC-FR-ERR-01-01 | FR-ERR-01 | No internet page with Retry [SMOKE] | Network disabled | 1) Navigate to https://example.com/ | No internet page shown with Retry button | Manual | P0 |
| TC-FR-ERR-01-02 | FR-ERR-01 | Retry succeeds after network restored | No internet page shown | 1) Enable network<br>2) Click Retry | Requested page loads | Manual | P0 |
| TC-FR-ERR-01-03 | FR-ERR-01 | Retry while still offline keeps page | No internet page shown; network off | 1) Click Retry | Same page remains; no crash; no duplicate tabs | Manual | P0 |
| TC-FR-ERR-01-04 | FR-ERR-01 | Offline detail rows | Network disabled | 1) Navigate to https://example.com/ | Rows for Network, Wi-Fi, Proxy and Error; Error shows the NSURLErrorDomain code received | Manual | P0 |
| TC-FR-ERR-02-01 | FR-ERR-02 | Server 404 page is shown as sent [SMOKE] | Fixture /missing returns 404 with its own body | 1) Navigate to /missing | The server's own 404 body is shown; no Lethe error page (01 OD-15; built in T-104, checked by `m1_verify` FR-ERR-02-404-server-page) | Manual | P0 |
| TC-FR-ERR-02-02 | FR-ERR-02 | Unreachable host shows error page | Host nonexistent.invalid | 1) Navigate to https://nonexistent.invalid/ | Unreachable host error page shown with Retry and Go back | Manual | P0 |
| TC-FR-ERR-02-03 | FR-ERR-02 | Go back returns to previous page | Prior page /ok then /missing | 1) Click Go back | /ok shown | Manual | P0 |
| TC-FR-ERR-03-01 | FR-ERR-03 | Crashed tab shows crash page with Reload | Fixture /crash triggers WebView termination (debug build) | 1) Navigate to /crash<br>2) Observe tab | Crash page shown with Reload; other tabs unaffected | Manual | P1 |
| TC-FR-ERR-03-02 | FR-ERR-03 | Reload recovers crashed tab | Crash page shown | 1) Click Reload | Tab reloads /crash or safe page; app stable | Manual | P1 |
| TC-FR-ERR-03-03 | FR-ERR-03 | Crash does not take down browser | Three tabs, one crashes | 1) Trigger crash on tab 2<br>2) Check other tabs | Tabs 1 and 3 keep state; window remains | Manual | P1 |
| TC-FR-ERR-03-04 | FR-ERR-03 | Crash page detail rows and Close tab | Crash page shown | 1) Read rows<br>2) Click Close tab | Address and Reason shown; tab closes; other tabs unaffected | Manual | P1 |
| TC-FR-ERR-04-01 | FR-ERR-04 | Diagnose offline | Network off | 1) Click Diagnose | Checks listed with results | Manual | P2 |
| TC-FR-ERR-04-02 | FR-ERR-04 | Run again after recovery | Network restored | 1) Click Run again | Checks pass | Manual | P2 |
| TC-FR-ERR-02-04 | FR-ERR-02 | Search instead | Unreachable host page | 1) Click Search instead | Default engine searches the address | Manual | P0 |
| TC-FR-ERR-02-05 | FR-ERR-02 | Unreachable detail rows and long address | Host nonexistent.invalid with a long path | 1) Navigate | Rows show the full address (wrapped) and the NSURLErrorDomain code; markup in the address is shown as text, not run | Manual | P0 |

### NFR

| TC ID | FR/NFR ID | Title | Preconditions | Steps | Expected result | Type | Priority |
|---|---|---|---|---|---|---|---|
| TC-NFR-A11Y-01-01 | NFR-A11Y-01 | Full keyboard operation of core flows | Lethe running | 1) Using keyboard only: open tab, navigate, find, bookmark, close tab | All flows completed without pointer | Manual | NFR |
| TC-NFR-A11Y-01-02 | NFR-A11Y-01 | VoiceOver labels on icon-only controls | VoiceOver on | 1) Navigate sidebar controls with VO<br>2) Listen | Every icon-only control has a non-empty label | Manual | NFR |
| TC-NFR-A11Y-01-03 | NFR-A11Y-01 | Text contrast 4.5:1 and UI 3:1 | Design tokens | 1) Compute contrast of text/bg and UI element pairs with script over Lethe token values | Text >= 4.5:1; UI components >= 3:1 | Auto | NFR |
| TC-NFR-DIST-01-01 | NFR-DIST-01 | Release .app signed and notarized | Release build | 1) Run codesign --verify --deep --strict Lethe.app<br>2) spctl -a -vvv Lethe.app<br>3) Staple check xcrun stapler validate Lethe.dmg | All checks pass | Auto | NFR |
| TC-NFR-DIST-01-02 | NFR-DIST-01 | DMG opens and installs | Release DMG downloaded to clean user | 1) Mount dmg<br>2) Drag to Applications<br>3) Launch from Applications | App launches without Gatekeeper block | Manual | NFR |
| TC-NFR-DIST-02-01 | NFR-DIST-02 | Lethe identifiers and internal pages | Local .app build with a temporary profile | 1) Check crate, executable, bundle, icon, environment, menu and UI names<br>2) Open new tab and a local error fixture<br>3) Check `lethe://` and CSP | Lethe naming and internal routes work; CSP boundaries remain intact | Manual | NFR |
| TC-NFR-DIST-02-02 | NFR-DIST-02 | Data of the former name is ignored | Temporary home directory that also holds a directory and database file named after the former app, plus the former environment variables set | 1) Launch Lethe with the temporary home<br>2) Check the profile path, database name and internal URL scheme<br>3) Check the old directory afterwards | Lethe uses `Lethe/` and `lethe.db` only; the old directory and variables are neither read nor changed; no old-scheme URL loads | Manual | NFR |
| TC-NFR-PERF-01-01 | NFR-PERF-01 | Cold start to interactive window <= 1.0 s | Apple Silicon Mac, Lethe not running, no session restore data, caches cleared (purge) | 1) Run measurement script (to be created in M1) (N=10, time from exec to first window interactive event via os_signpost)<br>2) Report p50 and max | p50 <= 1.0 s; pass threshold: all 10 runs <= 1.0 s (report p95) | Auto | NFR |
| TC-NFR-PERF-01-02 | NFR-PERF-01 | Warm start to interactive window <= 0.5 s | Lethe run once before; not force quit | 1) Run measurement script (to be created in M1) N=10 | p50 <= 0.5 s | Auto | NFR |
| TC-NFR-PERF-01-03 | NFR-PERF-01 | Cold start with 500-tab session still within budget (edge) | Session file with 500 tabs present | 1) Run cold start with 500 tabs<br>2) Measure interactive time | Interactive within 1.0 s; tabs may lazy-load | Manual | NFR |
| TC-NFR-PERF-02-01 | NFR-PERF-02 | Tab switch <= 100 ms | 10 tabs open with loaded fixture pages | 1) Run UI automation script that clicks each tab 50 times; record os_signpost durations | p95 <= 100 ms | Auto | NFR |
| TC-NFR-PERF-02-02 | NFR-PERF-02 | Command palette opens <= 100 ms | Lethe running | 1) Script Cmd+K 50 times; measure to first frame of palette | p95 <= 100 ms | Auto | NFR |
| TC-NFR-PERF-02-03 | NFR-PERF-02 | Sidebar animation holds 60 fps | Sidebar toggle animation | 1) Record with Instruments Animation Hitches or CoreAnimation FPS<br>2) Toggle sidebar 20 times | Average >= 58 fps and no frame over 33 ms | Auto (`perf_verify`) + manual | NFR |
| TC-NFR-PERF-03-01 | NFR-PERF-03 | Idle shell RAM <= 250 MB with one tab | Lethe running with one blank tab for 60 s, content process excluded | 1) Measure RSS of browser shell process via ps -o rss= -p PID<br>2) Average over 60 s sampling | Average RSS <= 250 MB (shell only, excluding WebContent processes) | Auto | NFR |
| TC-NFR-PERF-03-02 | NFR-PERF-03 | Measurement baseline recorded after M1 | M1 build available | 1) Record baseline in 06-PROGRESS-TRACKER.md | Baseline value recorded; target finalized (PRD note) | Manual | NFR |
| TC-NFR-PLAT-01-01 | NFR-PLAT-01 | Runs on Apple Silicon macOS minimum | Apple Silicon Mac, macOS 14+ (A3) | 1) Install build<br>2) Launch<br>3) Run smoke set | Launches and passes SMOKE set | Manual | NFR |
| TC-NFR-PLAT-01-02 | NFR-PLAT-01 | Fails cleanly on unsupported OS (edge) | macOS 13 VM if available | 1) Launch build | Clear message or refusal; no undefined crash | Manual | NFR |
| TC-NFR-COMPAT-01-01 | NFR-COMPAT-01 | Pages receive Safari's user agent | Local page | 1) Run `privacy_verify` | `navigator.userAgent` has `Version/` and `Safari/605.1.15` | Auto | NFR |
| TC-NFR-COMPAT-01-02 | NFR-COMPAT-01 | Search and video sites show their current pages | Network, new build | 1) Open google.com and youtube.com in a normal and a private tab<br>2) Compare with Safari | Same page version as Safari | Manual | NFR |
| TC-NFR-COMPAT-01-03 | NFR-COMPAT-01 | Page without its own background is white | Dark mode | 1) Open a page that sets no background | White page, no dark strip at the edge | Auto (`layout_verify`) + manual | NFR |
| TC-NFR-REL-01-01 | NFR-REL-01 | Force quit preserves bookmarks and history | Bookmarks and history entries present | 1) Add bookmark, visit page<br>2) kill -9 Lethe<br>3) Relaunch<br>4) Check | Bookmark and history entry present | Manual | NFR |
| TC-NFR-REL-01-02 | NFR-REL-01 | Atomic write under interruption (integration) | Temp profile dir | 1) Run cargo test --test store_atomic<br>2) Interrupt write mid-way | Old file intact; no truncated files | Auto | NFR |
| TC-NFR-REL-01-03 | NFR-REL-01 | Session restore after force quit | 5 tabs open | 1) kill -9<br>2) Relaunch | Tabs and active tab restored (see FR-TAB-10) | Manual | NFR |
| TC-NFR-SEC-01-01 | NFR-SEC-01 | No unsafe block without SAFETY comment | Source tree present | 1) Run grep -rn 'unsafe' src/<br>2) For each hit check preceding line for '// SAFETY:' | Zero unsafe blocks without SAFETY comment | Auto | NFR |
| TC-NFR-SEC-01-02 | NFR-SEC-01 | cargo audit clean at release | Cargo.lock present; cargo-audit installed | 1) Run cargo audit | Zero vulnerabilities; any warning accepted in writing with ID | Auto | NFR |
| TC-NFR-SEC-02-01 | NFR-SEC-02 | No usage telemetry traffic; crash reports off | Lethe fresh profile; proxy or Little Snitch logging | 1) Start Lethe<br>2) Browse fixture for 5 min with no update check<br>3) Inspect logs | No connections except to pages the user navigated to | Manual | NFR |
| TC-NFR-SEC-02-02 | NFR-SEC-02 | Update check is opt-in and documented | Fresh profile | 1) Check settings default<br>2) Read docs | Update check off by default; documented in privacy doc | Manual | NFR |
| TC-NFR-SEC-02-03 | NFR-SEC-02 | Update check only after opt-in | Update check off | 1) Start Lethe<br>2) Monitor network 5 min | No update request sent | Auto | NFR |
| TC-NFR-UX-01-01 | NFR-UX-01 | Dark only; no light theme | Set system appearance to Light | 1) Switch macOS to light mode<br>2) Observe Lethe | Lethe stays dark | Manual | NFR |
| TC-NFR-UX-01-02 | NFR-UX-01 | Colors come from Lethe tokens only | Source tree | 1) grep for hex color literals outside token file | No hard-coded colors outside token file | Auto | NFR |
| TC-NFR-UX-01-03 | NFR-UX-01 | SF Pro Rounded only and Lucide 1.5 stroke icons | App running | 1) Inspect fonts used<br>2) Inspect icon stroke width | Font SF Pro Rounded (not plain SF Pro); icon stroke 1.5 | Manual | NFR |
| TC-NFR-PERF-04-01 | NFR-PERF-04 | Memory with 40 tabs | Release build; fixed local fixtures | 1) Open 40 tabs<br>2) Wait past sleep delay<br>3) Sum footprint of all processes | Value logged in 06; target: 40 fixture tabs, 39 asleep, at most 150 MB total (`PERF_SLEEP=1 cargo run --release -p lethe-platform-macos --example perf_baseline`) | Manual | NFR |
| TC-NFR-OSS-01-01 | NFR-OSS-01 | Required files present | Release candidate | 1) Check repository | LICENSE, README, CONTRIBUTING present | Manual | NFR |
| TC-NFR-OSS-01-02 | NFR-OSS-01 | No secrets or personal data | Full history | 1) Run secret scan<br>2) Search for personal emails and home paths | No findings | Manual | NFR |
| TC-NFR-OSS-01-03 | NFR-OSS-01 | Notices ship with the build and are current | Release candidate | 1) Run `scripts/check.sh`<br>2) Open `Lethe.app/Contents/Resources` | Check passes; `LICENSE` and `THIRD_PARTY_LICENSES.txt` are in the bundle | Manual | NFR |

## 5. Regression suite

Smoke set: 20 cases marked SMOKE in section 4. Run on every release candidate before full regression.

| # | TC ID | FR ID | Title |
|---|---|---|---|
| 1 | TC-FR-NAV-01-01 | FR-NAV-01 | Navigate to typed HTTPS URL |
| 2 | TC-FR-NAV-02-01 | FR-NAV-02 | Back and Forward enabled state follows history |
| 3 | TC-FR-NAV-03-01 | FR-NAV-03 | Lock icon shown for valid HTTPS |
| 4 | TC-FR-NAV-04-01 | FR-NAV-04 | Cmd+L focuses and selects all address text |
| 5 | TC-FR-TAB-01-01 | FR-TAB-01 | Cmd+T opens new tab and focuses address bar |
| 6 | TC-FR-TAB-02-01 | FR-TAB-02 | Click tab in sidebar switches content |
| 7 | TC-FR-TAB-03-01 | FR-TAB-03 | Pin tab via context menu moves it to pinned grid |
| 8 | TC-FR-TAB-08-01 | FR-TAB-08 | Cmd+S collapses sidebar to top toolbar |
| 9 | TC-FR-TAB-10-01 | FR-TAB-10 | Normal quit restores tabs, pins, order, active tab |
| 10 | TC-FR-CMD-01-01 | FR-CMD-01 | Cmd+K opens palette over scrim |
| 11 | TC-FR-FIND-01-01 | FR-FIND-01 | Cmd+F opens find bar; highlights incrementally |
| 12 | TC-FR-DL-01-01 | FR-DL-01 | Link to file downloads to ~/Downloads |
| 13 | TC-FR-DL-02-01 | FR-DL-02 | Active download shows progress bar |
| 14 | TC-FR-HIS-01-01 | FR-HIS-01 | Visited page recorded with title, URL, time |
| 15 | TC-FR-BKM-01-01 | FR-BKM-01 | Cmd+D adds bookmark with name and folder |
| 16 | TC-FR-SEC-05-01 | FR-SEC-05 | Certificate error shows interstitial with Go back primary |
| 17 | TC-FR-SEC-06-01 | FR-SEC-06 | Private window shows distinct banner |
| 18 | TC-FR-ERR-01-01 | FR-ERR-01 | No internet page with Retry |
| 19 | TC-FR-ERR-02-01 | FR-ERR-02 | 404 page shows Retry and Go back |
| 20 | TC-FR-SET-01-01 | FR-SET-01 | Settings window shows all nav sections |

Full regression per milestone (M1–M4): all P0 and P1 cases plus unit and integration suites. Release (M4): all P0, P1 cases and NFR rows, plus P2 cases for enabled features.

## 6. Traceability matrix

Generated by script from 02-PRD.md (FR/NFR IDs) and the test case table above. Coverage: FRs with zero TCs = 0; NFRs with zero TCs = 0.

| FR/NFR ID | Priority | TC count | TC IDs |
|---|---|---|---|
| FR-NAV-01 | P0 | 4 | TC-FR-NAV-01-01, TC-FR-NAV-01-02, TC-FR-NAV-01-03, TC-FR-NAV-01-04 |
| FR-NAV-02 | P0 | 3 | TC-FR-NAV-02-01, TC-FR-NAV-02-02, TC-FR-NAV-02-03 |
| FR-NAV-03 | P0 | 4 | TC-FR-NAV-03-01, TC-FR-NAV-03-02, TC-FR-NAV-03-03, TC-FR-NAV-03-04 |
| FR-NAV-04 | P0 | 3 | TC-FR-NAV-04-01, TC-FR-NAV-04-02, TC-FR-NAV-04-03 |
| FR-NAV-05 | P1 | 2 | TC-FR-NAV-05-01, TC-FR-NAV-05-02 |
| FR-NAV-06 | P0 | 4 | TC-FR-NAV-06-01, TC-FR-NAV-06-02, TC-FR-NAV-06-03, TC-FR-NAV-06-04 |
| FR-NAV-07 | P1 | 3 | TC-FR-NAV-07-01, TC-FR-NAV-07-02, TC-FR-NAV-07-03 |
| FR-NAV-08 | P2 | 2 | TC-FR-NAV-08-01, TC-FR-NAV-08-02 |
| FR-TAB-01 | P0 | 5 | TC-FR-TAB-01-01, TC-FR-TAB-01-02, TC-FR-TAB-01-03, TC-FR-TAB-01-04, TC-FR-TAB-01-05 |
| FR-TAB-02 | P0 | 3 | TC-FR-TAB-02-01, TC-FR-TAB-02-02, TC-FR-TAB-02-03 |
| FR-TAB-03 | P0 | 6 | TC-FR-TAB-03-01, TC-FR-TAB-03-02, TC-FR-TAB-03-03, TC-FR-TAB-03-04, TC-FR-TAB-03-05, TC-FR-TAB-03-06 |
| FR-TAB-04 | P1 | 4 | TC-FR-TAB-04-01, TC-FR-TAB-04-02, TC-FR-TAB-04-03, TC-FR-TAB-04-04 |
| FR-TAB-05 | P1 | 5 | TC-FR-TAB-05-01, TC-FR-TAB-05-02, TC-FR-TAB-05-03, TC-FR-TAB-05-04, TC-FR-TAB-05-05 |
| FR-TAB-06 | P1 | 3 | TC-FR-TAB-06-01, TC-FR-TAB-06-02, TC-FR-TAB-06-03 |
| FR-TAB-07 | P1 | 3 | TC-FR-TAB-07-01, TC-FR-TAB-07-02, TC-FR-TAB-07-03 |
| FR-TAB-08 | P0 | 4 | TC-FR-TAB-08-01, TC-FR-TAB-08-02, TC-FR-TAB-08-03, TC-FR-TAB-08-04 |
| FR-TAB-09 | P1 | 2 | TC-FR-TAB-09-01, TC-FR-TAB-09-02 |
| FR-TAB-10 | P0 | 4 | TC-FR-TAB-10-01, TC-FR-TAB-10-02, TC-FR-TAB-10-03, TC-FR-TAB-10-04 |
| FR-TAB-11 | P1 | 3 | TC-FR-TAB-11-01, TC-FR-TAB-11-02, TC-FR-TAB-11-03 |
| FR-TAB-12 | P2 | 2 | TC-FR-TAB-12-01, TC-FR-TAB-12-02, TC-FR-TAB-12-03 |
| FR-CMD-01 | P0 | 3 | TC-FR-CMD-01-01, TC-FR-CMD-01-02, TC-FR-CMD-01-03 |
| FR-CMD-02 | P0 | 4 | TC-FR-CMD-02-01, TC-FR-CMD-02-02, TC-FR-CMD-02-03, TC-FR-CMD-02-04 |
| FR-CMD-03 | P1 | 3 | TC-FR-CMD-03-01, TC-FR-CMD-03-02, TC-FR-CMD-03-03 |
| FR-CMD-04 | P1 | 2 | TC-FR-CMD-04-01, TC-FR-CMD-04-02 |
| FR-FIND-01 | P0 | 5 | TC-FR-FIND-01-01, TC-FR-FIND-01-02, TC-FR-FIND-01-03, TC-FR-FIND-01-04, TC-FR-FIND-01-05 |
| FR-FIND-02 | P2 | 2 | TC-FR-FIND-02-01, TC-FR-FIND-02-02 |
| FR-DL-01 | P0 | 4 | TC-FR-DL-01-01, TC-FR-DL-01-02, TC-FR-DL-01-03, TC-FR-DL-01-04 |
| FR-DL-02 | P0 | 4 | TC-FR-DL-02-01, TC-FR-DL-02-02, TC-FR-DL-02-03, TC-FR-DL-02-04 |
| FR-DL-03 | P0 | 3 | TC-FR-DL-03-01, TC-FR-DL-03-02, TC-FR-DL-03-03 |
| FR-DL-04 | P1 | 3 | TC-FR-DL-04-01, TC-FR-DL-04-02, TC-FR-DL-04-03 |
| FR-HIS-01 | P0 | 4 | TC-FR-HIS-01-01, TC-FR-HIS-01-02, TC-FR-HIS-01-03, TC-FR-HIS-01-04 |
| FR-HIS-02 | P0 | 4 | TC-FR-HIS-02-01, TC-FR-HIS-02-02, TC-FR-HIS-02-03, TC-FR-HIS-02-04 |
| FR-HIS-03 | P0 | 8 | TC-FR-HIS-03-01, TC-FR-HIS-03-02, TC-FR-HIS-03-03, TC-FR-HIS-03-04, TC-FR-HIS-03-05, TC-FR-HIS-03-06, TC-FR-HIS-03-07, TC-FR-HIS-03-08 |
| FR-HIS-04 | P2 | 2 | TC-FR-HIS-04-01, TC-FR-HIS-04-02 |
| FR-BKM-01 | P0 | 6 | TC-FR-BKM-01-01, TC-FR-BKM-01-02, TC-FR-BKM-01-03, TC-FR-BKM-01-04, TC-FR-BKM-01-05, TC-FR-BKM-01-06 |
| FR-BKM-02 | P1 | 6 | TC-FR-BKM-02-01, TC-FR-BKM-02-02, TC-FR-BKM-02-03, TC-FR-BKM-02-04, TC-FR-BKM-02-05, TC-FR-BKM-02-06 |
| FR-BKM-03 | P2 | 9 | TC-FR-BKM-03-01, TC-FR-BKM-03-02, TC-FR-BKM-03-03, TC-FR-BKM-03-04, TC-FR-BKM-03-05, TC-FR-BKM-03-06, TC-FR-BKM-03-07, TC-FR-BKM-03-08, TC-FR-BKM-03-09 |
| FR-BKM-04 | P1 | 5 | TC-FR-BKM-04-01, TC-FR-BKM-04-02, TC-FR-BKM-04-03, TC-FR-BKM-04-04, TC-FR-BKM-04-05 |
| FR-BKM-05 | P2 | 6 | TC-FR-BKM-05-01, TC-FR-BKM-05-02, TC-FR-BKM-05-03, TC-FR-BKM-05-04, TC-FR-BKM-05-05, TC-FR-BKM-05-06 |
| FR-SEC-01 | P0 | 3 | TC-FR-SEC-01-01, TC-FR-SEC-01-02, TC-FR-SEC-01-03 |
| FR-SEC-02 | P1 | 3 | TC-FR-SEC-02-01, TC-FR-SEC-02-02, TC-FR-SEC-02-03 |
| FR-SEC-03 | P1 | 4 | TC-FR-SEC-03-01, TC-FR-SEC-03-02, TC-FR-SEC-03-03, TC-FR-SEC-03-04 |
| FR-SEC-04 | P1 | 3 | TC-FR-SEC-04-01, TC-FR-SEC-04-02, TC-FR-SEC-04-03 |
| FR-SEC-05 | P0 | 5 | TC-FR-SEC-05-01, TC-FR-SEC-05-02, TC-FR-SEC-05-03, TC-FR-SEC-05-04, TC-FR-SEC-05-05 |
| FR-SEC-06 | P1 | 4 | TC-FR-SEC-06-01, TC-FR-SEC-06-02, TC-FR-SEC-06-03, TC-FR-SEC-06-04 |
| FR-SEC-07 | P2 | 7 | TC-FR-SEC-07-01, TC-FR-SEC-07-02, TC-FR-SEC-07-03, TC-FR-SEC-07-04, TC-FR-SEC-07-05, TC-FR-SEC-07-06, TC-FR-SEC-07-07 |
| FR-MENU-01 | P1 | 3 | TC-FR-MENU-01-01, TC-FR-MENU-01-02, TC-FR-MENU-01-03 |
| FR-MENU-02 | P1 | 4 | TC-FR-MENU-02-01, TC-FR-MENU-02-02, TC-FR-MENU-02-03, TC-FR-MENU-02-04 |
| FR-MENU-03 | P1 | 3 | TC-FR-MENU-03-01, TC-FR-MENU-03-02, TC-FR-MENU-03-03, TC-FR-MENU-03-04 |
| FR-MENU-04 | P1 | 4 | TC-FR-MENU-04-01, TC-FR-MENU-04-02, TC-FR-MENU-04-03, TC-FR-MENU-04-04 |
| FR-MENU-05 | P0 | 3 | TC-FR-MENU-05-01, TC-FR-MENU-05-02, TC-FR-MENU-05-03 |
| FR-MENU-06 | P0 | 4 | TC-FR-MENU-06-01, TC-FR-MENU-06-02, TC-FR-MENU-06-03, TC-FR-MENU-06-04 |
| FR-SET-01 | P0 | 3 | TC-FR-SET-01-01, TC-FR-SET-01-02, TC-FR-SET-01-03 |
| FR-SET-02 | P0 | 6 | TC-FR-SET-02-01, TC-FR-SET-02-02, TC-FR-SET-02-03, TC-FR-SET-02-04, TC-FR-SET-02-05, TC-FR-SET-02-06 |
| FR-SET-03 | P1 | 2 | TC-FR-SET-03-01, TC-FR-SET-03-02 |
| FR-SET-04 | P0 | 4 | TC-FR-SET-04-01, TC-FR-SET-04-02, TC-FR-SET-04-03, TC-FR-SET-04-05 |
| FR-SET-05 | P1 | 3 | TC-FR-SET-05-01, TC-FR-SET-05-02, TC-FR-SET-05-03 |
| FR-SET-06 | P1 | 2 | TC-FR-SET-06-01, TC-FR-SET-06-02 |
| FR-SET-07 | P1 | 3 | TC-FR-SET-07-01, TC-FR-SET-07-02, TC-FR-SET-07-03 |
| FR-SET-08 | P0 | 3 | TC-FR-SET-08-01, TC-FR-SET-08-02, TC-FR-SET-08-03 |
| FR-ONB-01 | P1 | 3 | TC-FR-ONB-01-01, TC-FR-ONB-01-02, TC-FR-ONB-01-03 |
| FR-ADV-01 | P1 | 4 | TC-FR-ADV-01-01, TC-FR-ADV-01-02, TC-FR-ADV-01-03, TC-FR-ADV-01-04, TC-FR-ADV-01-05, TC-FR-ADV-01-06, TC-FR-ADV-01-07 |
| FR-ADV-02 | P2 (DROPPED) | 2 | TC-FR-ADV-02-01, TC-FR-ADV-02-02 |
| FR-ADV-03 | P1 | 3 | TC-FR-ADV-03-01, TC-FR-ADV-03-02, TC-FR-ADV-03-03 |
| FR-ADV-04 | P1 | 4 | TC-FR-ADV-04-01, TC-FR-ADV-04-02, TC-FR-ADV-04-03, TC-FR-ADV-04-04 |
| FR-ERR-01 | P0 | 4 | TC-FR-ERR-01-01, TC-FR-ERR-01-02, TC-FR-ERR-01-03, TC-FR-ERR-01-04 |
| FR-ERR-02 | P0 | 5 | TC-FR-ERR-02-01, TC-FR-ERR-02-02, TC-FR-ERR-02-03, TC-FR-ERR-02-04, TC-FR-ERR-02-05 |
| FR-ERR-03 | P1 | 4 | TC-FR-ERR-03-01, TC-FR-ERR-03-02, TC-FR-ERR-03-03, TC-FR-ERR-03-04 |
| NFR-PERF-01 | NFR | 3 | TC-NFR-PERF-01-01, TC-NFR-PERF-01-02, TC-NFR-PERF-01-03 |
| NFR-PERF-02 | NFR | 3 | TC-NFR-PERF-02-01, TC-NFR-PERF-02-02, TC-NFR-PERF-02-03 |
| NFR-PERF-03 | NFR | 2 | TC-NFR-PERF-03-01, TC-NFR-PERF-03-02 |
| NFR-SEC-01 | NFR | 2 | TC-NFR-SEC-01-01, TC-NFR-SEC-01-02 |
| NFR-SEC-02 | NFR | 3 | TC-NFR-SEC-02-01, TC-NFR-SEC-02-02, TC-NFR-SEC-02-03 |
| NFR-A11Y-01 | NFR | 3 | TC-NFR-A11Y-01-01, TC-NFR-A11Y-01-02, TC-NFR-A11Y-01-03 |
| NFR-UX-01 | NFR | 3 | TC-NFR-UX-01-01, TC-NFR-UX-01-02, TC-NFR-UX-01-03 |
| NFR-REL-01 | NFR | 3 | TC-NFR-REL-01-01, TC-NFR-REL-01-02, TC-NFR-REL-01-03 |
| NFR-PLAT-01 | NFR | 2 | TC-NFR-PLAT-01-01, TC-NFR-PLAT-01-02 |
| NFR-COMPAT-01 | NFR | 3 | TC-NFR-COMPAT-01-01, TC-NFR-COMPAT-01-02, TC-NFR-COMPAT-01-03 |
| NFR-DIST-01 | NFR | 2 | TC-NFR-DIST-01-01, TC-NFR-DIST-01-02 |
| NFR-DIST-02 | NFR | 2 | TC-NFR-DIST-02-01, TC-NFR-DIST-02-02 |
| FR-TAB-13 | P0 | 5 | TC-FR-TAB-13-01, TC-FR-TAB-13-02, TC-FR-TAB-13-03, TC-FR-TAB-13-04, TC-FR-TAB-13-05 |
| FR-TAB-14 | P0 | 4 | TC-FR-TAB-14-01, TC-FR-TAB-14-02, TC-FR-TAB-14-03, TC-FR-TAB-14-04 |
| FR-TAB-15 | P1 | 2 | TC-FR-TAB-15-01, TC-FR-TAB-15-02 |
| FR-TAB-16 | P1 | 4 | TC-FR-TAB-16-01, TC-FR-TAB-16-02, TC-FR-TAB-16-03, TC-FR-TAB-16-04 |
| FR-TAB-17 | P2 | 2 | TC-FR-TAB-17-01, TC-FR-TAB-17-02 |
| FR-SET-09 | P0 | 3 | TC-FR-SET-09-01, TC-FR-SET-09-02, TC-FR-SET-09-03 |
| FR-SET-10 | P1 | 3 | TC-FR-SET-10-01, TC-FR-SET-10-02, TC-FR-SET-10-03, TC-FR-SET-10-04 |
| FR-SET-11 | P1 | 2 | TC-FR-SET-11-01, TC-FR-SET-11-02 |
| FR-SET-12 | P2 | 2 | TC-FR-SET-12-01, TC-FR-SET-12-02 |
| FR-SET-13 | P1 | 3 | TC-FR-SET-13-01, TC-FR-SET-13-02, TC-FR-SET-13-03 |
| FR-ONB-02 | P1 | 3 | TC-FR-ONB-02-01, TC-FR-ONB-02-02, TC-FR-ONB-02-03 |
| FR-ERR-04 | P2 | 2 | TC-FR-ERR-04-01, TC-FR-ERR-04-02 |
| NFR-PERF-04 | NFR | 1 | TC-NFR-PERF-04-01 |
| NFR-OSS-01 | NFR | 3 | TC-NFR-OSS-01-01, TC-NFR-OSS-01-02, TC-NFR-OSS-01-03 |
| FR-NAV-09 | P1 | 6 | TC-FR-NAV-09-01, TC-FR-NAV-09-02, TC-FR-NAV-09-03, TC-FR-NAV-09-04, TC-FR-NAV-09-05, TC-FR-NAV-09-06 |
| FR-SEC-08 | P1 | 2 | TC-FR-SEC-08-01, TC-FR-SEC-08-02 |
| FR-SET-14 | P1 | 2 | TC-FR-SET-14-01, TC-FR-SET-14-02 |

Count summary:

| Metric | Value |
|---|---|
| FRs in PRD | 81 |
| P0 / P1 / P2 FRs | 33 / 38 / 10 |
| NFRs in PRD | 14 |
| Test cases total | 342 |
| Auto / Auto and manual / Manual / N/A | 29 / 22 / 288 / 3 |
| SMOKE cases | 20 |
| FRs with zero TCs | 0 |
| NFRs with zero TCs | 0 |
| Minimum TCs on any P0 FR (min 3) | 3 |

## 7. Execution log template

One row per executed TC per build. Empty until execution starts. Result values: Pass, Fail, Blocked.

| TC ID | Date | Build | Result | Defect ID | Notes |
|---|---|---|---|---|---|
