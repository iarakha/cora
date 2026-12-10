# Lethe Browser — Business Requirements Document (BRD)

> **Naming:** the product is **Lethe**: `lethe-*` crates, `lethe://`, `Lethe.app` and `LETHE_*`. The profile lives in `Lethe/` (database `lethe.db`); support for profiles, schemes and variables of the former name was removed on 2026-12-09. The bundle identifier is `app.lethebrowser.Lethe`. The Figma variable collection keeps its original name.

Version: 1.0.0 | Date: 2026-12-09 | Owner: Kay | Status: Draft for approval
Related: 02-PRD.md (scope, FR/NFR IDs), 03-TECH-ARCHITECTURE.md, 04-TEST-PLAN-FUNCTIONAL.md, 05-TEST-PLAN-UIUX.md, 06-PROGRESS-TRACKER.md

Lethe is an open-source project owned by Kay (decision 2026-12-08). Kay is currently the sole designer, developer and tester. No budget, revenue or market-share targets are set; a funding model is not decided (OD-16).

---

## 1. Purpose and background

Lethe is a minimal, dark-only, open-source browser for developers who keep many tabs open and want the browser to stay light. Version 1.0.0 targets macOS, built in Rust with Wry on WKWebView (ADR-001, confirmed). Windows and Linux are planned later. Its defining layout is a vertical sidebar in the style of Arc and Dia.

Purpose of this BRD:
- Turn Kay's goals for Lethe into measurable business objectives.
- Trace each business requirement (BR) to PRD functional (FR) and non-functional (NFR) requirements.
- Record constraints, risks and open decisions that shape the MVP.

Why build it (Kay's reasons, including the 2026-12-08 decisions):

- Developers with many open tabs need a browser that stays light (first target users).
- Open source, so anyone can use, inspect and contribute.
- Kay wants a quiet, distraction-free daily browser with a sidebar-first layout.
- Lethe doubles as a portfolio piece that shows native macOS, Rust and design-system work end to end.

---

## 2. Business objectives

Targets are for a solo, open-source project. Measurement is manual and local (see section 10).

| ID | Objective | Measurable success criterion | Evidence |
|---|---|---|---|
| BO-01 | Lethe is Kay's daily-driver browser | Used as primary browser for 30 consecutive days after MVP release | Local daily log; gap log of tasks that forced a switch to another browser |
| BO-02 | MVP delivered | 100% of P0 FRs pass in 04 and 05 test plans; every P1 FR either passes or has a recorded deferral decision | Test plan results; tracker in 06 |
| BO-03 | UI feels fast and quiet | NFR-PERF-01, -02 and -03 targets met on Apple Silicon | Timed measurements and Activity Monitor readings, logged in 06 |
| BO-04 | Portfolio-ready demo | One screen-recorded demo, a README, and screenshots matching the Figma frames, all published by Kay | Checklist complete in 06 |
| BO-05 | Privacy by default holds | No usage telemetry; idle network check shows no outbound traffic except opt-in update check; no crash report while the switch is off | Recorded idle `nettop`/`lsof` check, repeated per release |
| BO-06 | Release is trustworthy | Signed and notarized .dmg installs and launches on a clean macOS user account without Gatekeeper override | Install log and checklist in 06 |
| BO-07 | Scope stays controlled | No P2 item enters MVP without a logged decision; MVP non-goals (PRD section 2 and 9) not built | Scope change log in 06 |
| BO-08 | Stays light with many tabs | NFR-PERF-04 baseline recorded, then its target met | Footprint measurements logged in 06 |
| BO-09 | Ready to be open source | NFR-OSS-01 met: license, public repository, contributing guide, clean secret and personal-data scan | Checklist in 06 |

---

## 3. Scope

Scope aligns with PRD sections 2 (goals and non-goals) and 9 (out of scope). Items in the MVP column are the functional areas defined in PRD section 6. Priorities follow PRD section 5.

### 3.1 In scope (MVP)

| Area | Included | Priority |
|---|---|---|
| Navigation and address bar | FR-NAV-01..04, -06 (P0); FR-NAV-07, FR-NAV-05 (P1); FR-NAV-08 (P2); FR-NAV-09 (P1) | P0/P1/P2 |
| Tabs and sidebar | FR-TAB-01..03, -08, -10 (P0); FR-TAB-04..07, -09, -11 (P1); FR-TAB-12 (P2) | P0/P1/P2 |
| Command palette | FR-CMD-01, -02 (P0); FR-CMD-03, -04 (P1) | P0/P1 |
| Find in page | FR-FIND-01 (P0); FR-FIND-02 (P2) | P0/P2 |
| Downloads | FR-DL-01..03 (P0); FR-DL-04 (P1) | P0/P1 |
| History | FR-HIS-01..03 (P0); FR-HIS-04 (P2) | P0/P2 |
| Bookmarks | FR-BKM-01 (P0); FR-BKM-02 (P1); FR-BKM-03 (P2) | P0/P1/P2 |
| Site info, permissions, security | FR-SEC-01, -05 (P0); FR-SEC-02..04, -06, -08 (P1); FR-SEC-07 (P2) | P0/P1/P2 |
| Menus and sharing | FR-MENU-05 (P0); FR-MENU-01..04 (P1) | P0/P1 |
| Settings | FR-SET-01, -02, -04, -08 (P0); FR-SET-03, -05..07, -14 (P1) | P0/P1 |
| Onboarding | FR-ONB-01 (P1) | P1 |
| Advanced | FR-ADV-01, -03, -04 (P1); FR-ADV-02 (P2, DROPPED 2026-12-03) | P1/P2 |
| Error pages | FR-ERR-01, -02 (P0); FR-ERR-03 (P1) | P0/P1 |
| Tab lifecycle and task manager (new) | FR-TAB-13, -14 (P0); FR-TAB-15, -16 (P1); FR-TAB-17 (P2) | P0/P1/P2 |
| Performance, profiles, downloads, backup, open source (new) | FR-SET-09 (P0); FR-SET-10, -11, -13 (P1); FR-SET-12 (P2) | P0/P1/P2 |
| Import states and diagnosis (new) | FR-ONB-02 (P1); FR-ERR-04 (P2) | P1/P2 |
| Non-functional | NFR-PERF-01..03, NFR-SEC-01..02, NFR-A11Y-01, NFR-UX-01, NFR-REL-01, NFR-PLAT-01 (Apple Silicon), NFR-DIST-01 | Per PRD section 7 |
| Platform | macOS on Apple Silicon | MVP |

### 3.2 Out of scope (MVP)

| Item | Source |
|---|---|
| Windows and Linux builds (planned after 1.0.0) | PRD 2, 9 |
| Mobile | PRD 2 |
| Extensions ecosystem | PRD 2, 9 |
| Sync accounts | PRD 2, 9 |
| Spaces and folders in sidebar | PRD 2, 9 |
| Light theme | PRD 2, 9 |
| Custom accent colors | PRD 2, 9 |
| DevTools UI beyond the engine inspector | PRD 9 |
| Reading mode | PRD 9 |
| Translation engine | PRD 9 (see OD-06 on the translate setting) |
| Ad-blocking filter list management UI | PRD 9 |
| Universal binary | NFR-PLAT-01 (P2) |
| Resizable sidebar | FR-TAB-09 (P2) |
| Remappable shortcuts | FR-SET-06 (P2) |

---

## 4. Stakeholders and roles

| Role | Person | Responsibilities |
|---|---|---|
| Owner, sponsor | Kay | Sets objectives, approves scope and releases |
| Designer | Kay | Owns Figma design system (file `o58WEkUowypEyP3zud1UU5`) |
| Developer | Kay | Rust app, build, CI, packaging |
| Tester | Kay | Functional and UI/UX test execution |
| First daily user | Kay | Daily-driver use; first verification of all BOs |
| Primary users | Developers with many tabs (PRD U1) | Use, report bugs |
| Contributors | Open-source community (none yet) | Issues and pull requests, reviewed by Kay |

No funders are assumed.

---

## 5. Competitive landscape

Positioning is neutral and based on public knowledge. Items marked **unverified** need checking against a primary source before use in the portfolio write-up. This section does not contain market-share, user-count or revenue data.

| Product | Vendor | Engine (public) | Vertical sidebar / tabs | Positioning (public) | Notes |
|---|---|---|---|---|---|
| Arc | The Browser Company | Chromium-based (public) | Yes, sidebar-first | Sidebar-first browser | Lethe's direct design reference for the sidebar |
| Dia | The Browser Company | Chromium-based (unverified) | Yes (unverified detail) | AI-first browser | Lethe excludes AI features (PRD U2; FR-ADV-02 dropped 2026-12-03). Availability status unverified |
| Safari | Apple | WebKit | Unverified for vertical tabs | Default macOS browser, privacy features | Same engine family as Lethe's planned WKWebView |
| Chrome | Google | Chromium / Blink | Unverified for native vertical tabs | Cross-platform, extension ecosystem | Extension ecosystem is a non-goal for Lethe |
| Zen | Zen Browser project | Firefox-based (public) | Yes (public) | Open-source, vertical-tab focused | Verify current release status |
| Orion | Kagi | WebKit-based (unverified detail) | Unverified | macOS-focused, WebKit | Verify current feature set and engine details |

Lethe's differentiators, stated as design intent (not market claims):
- Sidebar-only navigation surface (PRD G2).
- Dark-only, single neutral accent, SF Pro Rounded only (PRD G3).
- No AI, sync or usage telemetry (PRD G4, NFR-SEC-02).

Constraint: because Lethe uses WKWebView (A1, confirmed), it shares the WebKit engine family with Safari and Orion and inherits WKWebView limits (R1), not those of Chromium-based browsers.

---

## 6. Business requirements and traceability

Each BR maps to PRD FR and NFR IDs. All IDs below exist in 02-PRD.md.

| BR | Business requirement | Linked objectives | PRD FR / NFR IDs | Priority |
|---|---|---|---|---|
| BR-01 | Kay can browse daily on Lethe for normal web tasks | BO-01 | FR-NAV-01, -02, -03, -06, -08; FR-MENU-04; FR-TAB-01, -02, -03; FR-FIND-01; FR-DL-01, -02, -03; FR-ERR-01, -02, -03; FR-HIS-01 | P0 |
| BR-02 | The sidebar is the primary navigation surface for tabs; the address bar and navigation buttons sit in the header above the page (Kay, 2026-12-10) | BO-01, BO-04 | FR-TAB-02, -03, -04, -05, -06, -08, -09; FR-SET-05, -14; FR-NAV-09; FR-CMD-01, -02; NFR-UX-01 | P0 |
| BR-03 | The UI responds quickly and feels calm | BO-03 | NFR-PERF-01, -02, -03; FR-TAB-08 (peek and animation); FR-TAB-12 (discard under memory pressure) | P0 |
| BR-04 | Privacy is on by default with no usage telemetry | BO-05 | NFR-SEC-02; FR-SEC-08; FR-SEC-03, -04, -06; FR-HIS-03; FR-SEC-01; FR-SEC-02; FR-NAV-07; FR-HIS-01 | P0/P1 |
| BR-05 | User data survives crashes and restarts | BO-01, BO-02 | NFR-REL-01; FR-TAB-10; FR-HIS-02; FR-BKM-01; FR-SET-08; FR-DL-03 | P0 |
| BR-06 | The app is secure and signed for distribution | BO-06 | NFR-SEC-01; NFR-DIST-01; FR-SEC-05; FR-DL-04; FR-SEC-07 (P2) | P0 |
| BR-07 | Full keyboard use and accessibility | BO-02 | NFR-A11Y-01; FR-NAV-04; FR-TAB-02; FR-CMD-02; FR-TAB-07 | P0 |
| BR-08 | Consistent, dark-only design system | BO-04 | NFR-UX-01; FR-SET-03; FR-TAB-09 | P0/P1 |
| BR-09 | Native macOS integration | BO-01, BO-06 | FR-MENU-05; FR-MENU-02; FR-SET-02; FR-ONB-01; FR-MENU-03; NFR-PLAT-01 | P0/P1 |
| BR-10 | Power-user navigation without the mouse | BO-01 | FR-CMD-01..04; FR-TAB-07; FR-NAV-04, -05; FR-SET-06 | P0/P1 |
| BR-11 | Portfolio-visible advanced features | BO-04 | FR-ADV-01, -03, -04; FR-TAB-11; FR-ADV-02 (dropped 2026-12-03) | P1/P2 |
| BR-12 | Scope stays within the MVP boundary | BO-07 | PRD section 2 and 9 non-goals; PRD A5 and R3 (no FR IDs) | Governance |
| BR-13 | Users can move bookmarks and history in from other browsers | BO-01 | FR-BKM-03 | P2 |
| BR-14 | Many tabs stay light | BO-08, BO-03 | FR-TAB-12, -13, -14, -15, -16, -17; FR-SET-09; NFR-PERF-04 | P0/P1 |
| BR-15 | Anyone can use, inspect and contribute | BO-09 | FR-SET-13; NFR-OSS-01 | P1 |
| BR-16 | Users control separate contexts and their data | BO-01 | FR-SET-10, -11, -12; FR-ONB-02; FR-ERR-04 | P1/P2 |

### 6.1 Coverage check

Every FR and NFR in 02-PRD.md must map to at least one BR, or be recorded as a deliberate governance-only item.

| PRD group | Coverage |
|---|---|
| FR-NAV-01..09 | BR-01, BR-02, BR-04, BR-07, BR-10 |
| FR-TAB-01..12 | BR-01, BR-02, BR-03, BR-05, BR-07, BR-08, BR-11 |
| FR-CMD-01..04 | BR-02, BR-07, BR-10 |
| FR-FIND-01..02 | BR-01 |
| FR-DL-01..04 | BR-01, BR-05, BR-06 |
| FR-HIS-01..04 | BR-01, BR-04, BR-05 |
| FR-BKM-01..03 | BR-05, BR-13 |
| FR-SEC-01..08 | BR-04, BR-06 |
| FR-MENU-01..05 | BR-01 (FR-MENU-04), BR-09, BR-10 (FR-MENU-05 native shortcuts) |
| FR-SET-01..08 | BR-04, BR-08, BR-09, BR-10, BR-05 (FR-SET-08) |
| FR-SET-14 | BR-02 |
| FR-ONB-01 | BR-09 |
| FR-ADV-01..04 | BR-11 |
| FR-ERR-01..03 | BR-01 |
| NFR-PERF-01..03 | BR-03 |
| NFR-SEC-01..02 | BR-04, BR-06 |
| NFR-A11Y-01 | BR-07 |
| NFR-UX-01 | BR-02, BR-08 |
| NFR-REL-01 | BR-05 |
| NFR-PLAT-01 | BR-09 |
| NFR-DIST-01 | BR-06 |
| FR-TAB-13..17, FR-SET-09, NFR-PERF-04 | BR-14 |
| FR-SET-13, NFR-OSS-01 | BR-15 |
| FR-SET-10..12, FR-ONB-02, FR-ERR-04 | BR-16 |

---

## 7. Constraints

| ID | Constraint | Impact |
|---|---|---|
| C-01 | Solo capacity: one developer; weekly hours available not quantified | Scope cut to P0 first; P1/P2 can slip without breaking MVP |
| C-02 | Figma Starter plan | Design system must stay within Starter plan limits; plan limits to be verified before the design file grows |
| C-03 | Version 1.0.0 is macOS only (Apple Silicon, macOS 14+); Windows and Linux later | No cross-platform abstractions in 1.0.0; keep platform code in `lethe-platform-macos` |
| C-04 | WKWebView limits: extension APIs, download APIs and content-blocking behavior differ from Chromium engines (R1) | Some FRs (FR-DL, FR-SEC-04, FR-SEC-07) may need a workaround or a deferred decision |
| C-05 | Rust toolchain not yet installed (A4) | Blocks M0 until installed |
| C-06 | No usage telemetry or analytics; crash reports opt-in only (NFR-SEC-02, FR-SEC-08) | All measurement is manual and local |
| C-07 | Dark-only theme and single neutral accent (NFR-UX-01, PRD G3) | No light theme or accent picker in any phase of MVP |
| C-08 | No milestone dates until M0 spike completes (R4) | Schedule tracked by milestone order M0 to M4, not calendar dates |

---

## 8. Assumptions and dependencies

### 8.1 Assumptions

| ID | Assumption | Source | Status |
|---|---|---|---|
| A1 | Engine is Rust with Wry on WKWebView | PRD A1, 03 ADR-001 | Confirmed (tracker B-02) |
| A2 | Chrome UI (sidebar, overlays) rendered as HTML/CSS in a WebView layer | PRD A2 | Undecided |
| A3 | macOS 14+ on Apple Silicon is the minimum target | PRD A3 | Confirmed 2026-12-03 (Kay accepted recommendation) |
| A4 | Rust toolchain installed on dev machine | PRD A4 | Not yet done (M0 blocker) |
| A5 | AI assistant panel dropped: no AI features in product | PRD A5 | Closed 2026-12-03 (Kay) |
| A6 | Brand is Lethe with the ripple logo; replaces `cora-crescent` | PRD A6 | Changed 2026-12-08; rebrand tracked in NFR-DIST-02 |

### 8.2 Dependencies

| Dependency | Needed for | Risk if unavailable |
|---|---|---|
| Figma file `o58WEkUowypEyP3zud1UU5` (sections UI · Core, Panels, Advanced, Settings; variable collection `Cora`) | All UI work, NFR-UX-01 | UI built without source of truth |
| Rust toolchain | M0 onward | No build |
| Wry and WKWebView (macOS system framework) | Engine, FR-NAV, FR-TAB | Engine switch required (OD-01) |
| Lucide icon set (1.5 stroke) | NFR-UX-01 | Icon license and version to verify before use |
| SF Pro Rounded font | NFR-UX-01 | Font licensing for distribution to verify |
| Apple Developer Program membership and signing identity | NFR-DIST-01, BO-06 | Release cannot be notarized (OD-08) |
| macOS 14+ test hardware or VM (Apple Silicon) | NFR-PLAT-01, NFR-PERF-01..03 | Performance targets cannot be verified |

---

## 9. Risks and mitigations

Likelihood (L) and impact (I) are Kay's solo estimates: H = high, M = medium, L = low. Risks R1 to R4 match PRD section 10.

| ID | Risk | L | I | Mitigation | Linked |
|---|---|---|---|---|---|
| R1 | WKWebView limits (extensions, download API, content blocking) compared with Chromium engines | H | M | Accept extensions as non-goal; design download and content blocking around WKWebView APIs; spike early in M0/M1 | C-04, FR-DL, FR-SEC-04 |
| R2 | Rust GUI and WebView integration complexity for custom sidebar chrome | M | H | M0 spike for window, WebView and sidebar; choose HTML/CSS vs native for chrome early (OD-02) | A2, NFR-PERF-02 |
| R3 | Scope creep: Figma covers post-MVP features (split view, PiP; AI panel dropped) | H | M | Priority tags (P0/P1/P2) enforced; scope change log (BO-07) | FR-ADV-02 (dropped), BR-12 |
| R4 | Solo capacity: milestone dates not set until M0 spike | H | M | Milestone order instead of dates; drop P1 items first | C-01, C-08 |
| R5 | Engine decision (A1) changes after M0 and invalidates work | L | H | Confirm in M0 spike before UI work; keep engine code behind a thin module boundary | A1, OD-01 |
| R6 | Performance targets missed on shell RAM or cold start | M | M | Measure M1 baseline before fixing NFR-PERF-03 target; profile early | NFR-PERF-01, -03 |
| R7 | Session restore or history loss on crash | M | H | Atomic writes for local data; crash tests in 04 | NFR-REL-01, FR-TAB-10 |
| R8 | Notarization or signing blocked (no developer account or certificate issues) | M | M | Confirm Apple Developer membership early (OD-08); test signing in M4 with a dry run | NFR-DIST-01, BO-06 |
| R9 | Font or icon licensing (SF Pro Rounded, Lucide) incompatible with distribution | L | M | Verify licenses before M4 packaging | NFR-UX-01 |
| R10 | Design drift between Figma and code | M | L | Use `Cora` variables only (NFR-UX-01); screenshot comparison in 05 | BO-04, NFR-UX-01 |
| R11 | No public WKWebView API for per-tab memory/CPU | M | H | Spike before FR-TAB-15; ship without those figures if not reachable | FR-TAB-15 |
| R12 | Sleeping tabs lose unsaved form input | H | H | Never sleep tabs with edited fields; test case | FR-TAB-13 |
| R13 | Publishing the repository exposes personal data (commit email, local paths in docs) | H | M | Review history and docs before going public | NFR-OSS-01 |
| R14 | A later Windows/Linux port needs replacements for WKWebView, Keychain and Finder features | M | M | Keep platform code in one crate | C-03 |
| R15 | Error pages promise detail (certificate reason, network checks) that WebKit or macOS may not expose | M | M | Show only what can be determined; spike before building (06 B-15) | FR-SEC-05, FR-ERR-04 |
| R16 | Onboarding asks users to accept a license and privacy policy that do not exist yet | H | H | Closed 2026-12-10: LICENSE (MPL-2.0, OD-11) and PRIVACY.md (OD-18) are in the repository and the policy is readable in the app. A legal review of the policy text is still advised | NFR-OSS-01, FR-ONB-01 |

---

## 10. Success metrics and KPIs

No usage analytics or telemetry (NFR-SEC-02). All metrics are measured locally by Kay and logged in 06-PROGRESS-TRACKER.md.

| KPI | Definition | Target | Method | Linked |
|---|---|---|---|---|
| Daily-driver streak | Consecutive days Lethe is the primary browser | 30 days | Manual daily log | BO-01 |
| Gap count | Tasks in the period that forced a switch to another browser | Logged; trend decreasing per release | Gap log file | BO-01 |
| P0 pass rate | P0 FRs passing in 04 and 05 | 100% | Test plan run | BO-02 |
| P1 disposition | P1 FRs passing or deferred with decision | 100% dispositioned | Tracker row per FR | BO-02, BO-07 |
| Cold start | Launch to interactive window | <= 1.0 s cold, <= 0.5 s warm | Stopwatch or `log` timestamps on M-series | NFR-PERF-01 |
| UI latency | Tab switch and palette open | <= 100 ms | Timed run in 05 | NFR-PERF-02 |
| Sidebar animation | Frame rate during sidebar animation | 60 fps | Instruments or visual check | NFR-PERF-02 |
| Idle shell RAM | Shell RAM with 1 tab, excluding page content | <= 250 MB (target confirmed after M1 baseline) | Activity Monitor reading | NFR-PERF-03 |
| Outbound traffic at idle | Network connections with no user navigation | 0, except opt-in update check | `nettop` or `lsof -i` capture | NFR-SEC-02, BO-05 |
| Accessibility | Controls with VoiceOver labels; contrast checks | 100% icon-only controls labeled; AA contrast | Manual VoiceOver pass; contrast tool | NFR-A11Y-01 |
| Unsafe code | `unsafe` blocks without `// SAFETY:` | 0 | `grep` in CI | NFR-SEC-01 |
| Dependency audit | `cargo audit` findings at release | 0 | `cargo audit` | NFR-SEC-01 |
| Release install | Signed and notarized install on clean account | Pass | Checklist in 06 | NFR-DIST-01, BO-06 |
| Session restore | Restore after force quit | Tabs, pins, order, active tab restored | Test case in 04 | NFR-REL-01, FR-TAB-10 |
| Memory with 40 tabs | Footprint of all Lethe processes, sleep on | Set after baseline | `footprint`, fixed fixtures | NFR-PERF-04, BO-08 |
| Open-source readiness | License, guide, scan | Pass | Checklist in 06 | NFR-OSS-01, BO-09 |

---

## 11. Open decisions

| ID | Decision | Options | Owner | Needed by | Linked |
|---|---|---|---|---|---|
| OD-01 | Confirm engine | RESOLVED: Wry on WKWebView (ADR-001, tracker B-02) | Kay | Closed | A1, R5 |
| OD-02 | Render chrome UI as HTML/CSS in WebView or as native | HTML/CSS, native | Kay | M0 spike | A2, R2 |
| OD-03 | Confirm minimum macOS version | RESOLVED 2026-12-03: macOS 14+ on Apple Silicon (recommendation accepted) | Kay | Closed | A3, NFR-PLAT-01 |
| OD-04 | AI assistant provider and whether FR-ADV-02 enters MVP | RESOLVED 2026-12-03: FR-ADV-02 dropped, no AI features | Kay | Closed | A5, R3 |
| OD-05 | Final logo | SUPERSEDED 2026-12-08: Lethe ripple logo replaces `cora-crescent` | Kay | Closed | A6, FR-SET-07 |
| OD-06 | Translate option in FR-SET-02 versus translation engine out of scope (PRD 9) | RESOLVED 2026-12-10: translate and display language removed from 1.0.0; search suggestions toggle removed from FR-SET-04 | Kay | Closed | FR-SET-02, FR-SET-04, PRD 9 |
| OD-07 | Idle RAM target for NFR-PERF-03 | Keep 250 MB or revise after M1 baseline | Kay | After M1 | NFR-PERF-03, R6 |
| OD-08 | Apple Developer Program membership and signing identity available | Yes or not yet; if not, enrol before M4 | Kay | Before M4 | NFR-DIST-01, R8 |
| OD-09 | Default search engine list | Set of engines to ship | Kay | Before M3 | FR-SET-04 |
| OD-10 | Milestone dates | Set after M0 spike, or keep milestone-order tracking only | Kay | After M0 | C-08, R4 |
| OD-11 | Open-source license | RESOLVED 2026-12-10: MPL-2.0 (file-level copyleft). LICENSE and the `license` field in `Cargo.toml` added 2026-12-10 (T-503) | Kay | Closed | NFR-OSS-01 |
| OD-12 | Public repository location (Source code, Report a bug) | RESOLVED 2026-12-10: GitHub, under Kay's personal account (Issues for bug reports). Exact repository address not set yet | Kay | Closed | FR-SET-13 |
| OD-13 | Main brand message | RESOLVED 2026-12-10: "Stays light, however many tabs you open." (light with many tabs, for developers). The Welcome subtitle already says the same | Kay | Closed | G5 |
| OD-14 | Default search engine | RESOLVED 2026-12-09: Google | Kay | Closed | FR-SET-04 |
| OD-15 | Replace a server's own 404 page? | RESOLVED 2026-12-10: show the server's own 404 page as it is; Lethe's error page stays only for an unreachable host (T-104 changes the code) | Kay | Closed | FR-ERR-02 |
| OD-16 | Funding | Donations or sponsors, search partnership, none | Kay | Not urgent | BR-15 |
| OD-17 | Where opt-in crash reports are sent | RESOLVED 2026-12-10: by email. Lethe opens a draft in the user's mail app, addressed to the project and with the report file attached; the user sends it. No server for now; a server may replace this once the app is stable. The project email address is not set yet | Kay | Closed | FR-SEC-08, NFR-SEC-02 |
| OD-18 | Privacy policy shown in onboarding | RESOLVED 2026-12-10: write a short privacy policy and keep the sentence in onboarding, linked to it. Written 2026-12-10 (PRIVACY.md); not legally reviewed | Kay | Closed | FR-ONB-01, NFR-OSS-01 |
| OD-19 | What closing the last window does (tracker B-17) | RESOLVED 2026-12-10: closing the last window quits Lethe at once, as built; Lethe does not stay running in the Dock and there is no Dock reopen. The session is saved on close and restored on the next launch (FR-SET-05) | Kay | Closed | FR-MENU-06, T-507 |

---

## 12. Approval

Approval means Kay agrees to the objectives, scope, traceability, constraints and risk list in this BRD as the basis for the PRD and test plans.

| Role | Name | Signature | Date |
|---|---|---|---|
| Owner, sponsor, designer, developer, tester | Kay | ______________________ | ____________ |

