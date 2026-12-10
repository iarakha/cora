# Lethe Browser — Task Plan

> **Naming:** the product is **Lethe**: `lethe-*` crates, `lethe://`, `Lethe.app` and `LETHE_*`. The profile lives in `Lethe/` (database `lethe.db`); support for profiles, schemes and variables of the former name was removed on 2026-12-09. The bundle identifier is `app.lethebrowser.Lethe`. The Figma variable collection keeps its original name.

Version: 1.0.0 | Date: 2026-12-09 | Owner: Kay | Status: Proposed order, not yet approved
Related: 02-PRD.md (requirements), 04 and 05 (test cases), 06-PROGRESS-TRACKER.md (status)

This plan gives the order of the remaining M5 work. Status lives only in 06; do not record it here. No dates or effort estimates are set. "Done when" always includes: listed test cases in 04/05 pass and the tracker row is updated.

## Stage 0. Decisions and spikes
These unblock later tasks and can run alongside stage 1.

| Task | Work | Refs | Unblocks | Done when |
|---|---|---|---|---|
| T-001 | Choose license and public repository | B-09, OD-11, OD-12 | T-304, T-503 | Both recorded in 01 |
| T-002 | Write the privacy policy or remove the acceptance sentence | B-16, OD-18, DD-22 | T-105 | Figma and 01 match the choice |
| T-003 | Decide crash report destination | B-13, OD-17 | T-308 | Recorded in 01 |
| T-004 | Decide 404 behaviour and main brand message | B-12, OD-13, OD-15 | T-104 | Recorded in 01 |
| T-005 | Decide the "Automatically update Lethe" default; add Skip to Welcome | DD-17, DD-21 | T-105, T-108 | Figma updated; GAP-22, GAP-25 closed |
| T-006 | Spike: per-tab memory and CPU | B-11 | T-302 | Feasibility written in 03 |
| T-007 | Spike: certificate detail and network checks | B-15 | T-103, T-403 | Feasibility written in 03 §5.5a |
| T-008 | Spike: password save and autofill | B-14 | T-404 | Feasibility written in 03 |

## Before Stage 1. Lethe rebrand and native window controls

| Task | Work | Refs | Depends on | Done when |
|---|---|---|---|---|
| T-501 | Rename code and assets to Lethe and remove all support for the former name (profile directory, database, scheme, environment variables). Bundle identifier `app.lethebrowser.Lethe`. | NFR-DIST-02, B-10 | Baseline approval | Identity and brand tests in 04/05 pass |
| T-507 | Native macOS window controls. Closing the last window quits Lethe at once (B-17 decided 2026-12-10: keep the built behavior; no code change, no Dock reopen). Align again with the top address bar when T-303 ships. | FR-MENU-06, B-17 | T-501 phase approval | Native functional/UI tests in 04/05 pass; the Dock reopen case TC-FR-MENU-06-04 is N/A (B-17) |

## Stage 1. Rework of built features

| Task | Work | Refs | Depends on | Done when |
|---|---|---|---|---|
| T-101 | Shared error page template: text column and detail rows | PRD 13.3, 03 §5.5a | None | TC-UI-ERROR-LAYOUT-01..03 pass |
| T-102 | Offline and crashed-tab pages on the template | FR-ERR-01, FR-ERR-03 | T-101 | TC-FR-ERR-01-*, -03-* pass |
| T-103 | Certificate page on the template | FR-SEC-05 | T-101, T-007 | TC-FR-SEC-05-* pass |
| T-104 | Unreachable and not-found pages; Search instead | FR-ERR-02 | T-101, T-004 | TC-FR-ERR-02-* pass |
| T-105 | Onboarding Privacy step | FR-ONB-01 | T-002, T-005 | TC-FR-ONB-01-* pass |
| T-106 | Sidebar Cmd+S; Save page Cmd+Shift+S | FR-TAB-08 | None | TC-FR-TAB-08-* pass |
| T-107 | Clear data dialog with time range | FR-HIS-03 | None | TC-FR-HIS-03-* pass |
| T-108 | Google as default engine; About shows the Rust architecture | FR-SET-04, FR-SET-07 | T-005 | TC-FR-SET-04-*, -07-* pass |

## Stage 2. Light with many tabs (P0)

| Task | Work | Refs | Depends on | Done when |
|---|---|---|---|---|
| T-201 | Record the memory baseline with 40 tabs, before tab sleep | NFR-PERF-04 | None | Numbers written in 06 |
| T-202 | Time-based tab sleep, never losing form input | FR-TAB-13 | T-201 | TC-FR-TAB-13-* pass |
| T-203 | Sleep exceptions and localhost | FR-TAB-14 | T-202 | TC-FR-TAB-14-* pass |
| T-204 | Performance settings | FR-SET-09 | T-202, T-203 | TC-FR-SET-09-* pass |
| T-205 | Measure again and set the memory target | NFR-PERF-04 | T-204 | Target recorded in 02 and 06 |

## Stage 3. P1 features

| Task | Work | Refs | Depends on | Done when |
|---|---|---|---|---|
| T-301 | Archived tabs with search and empty state | FR-TAB-16 | T-202 | TC-FR-TAB-16-* pass |
| T-302 | Task manager | FR-TAB-15 | T-006, T-202 | TC-FR-TAB-15-* pass |
| T-303 | Top address bar (now the only layout, also with the sidebar hidden; position setting removed 2026-12-10) and Show full URL | FR-NAV-09, FR-SET-14 | None | TC-FR-NAV-09-*, FR-SET-14-* pass |
| T-304 | About links: source, bug report, contribute | FR-SET-13 | T-001 | TC-FR-SET-13-* pass |
| T-305 | Import progress, success and failure | FR-ONB-02 | T-105 | TC-FR-ONB-02-* pass |
| T-306 | Downloads settings | FR-SET-11 | None | TC-FR-SET-11-* pass |
| T-307 | Profiles | FR-SET-10 | None | TC-FR-SET-10-* pass |
| T-308 | Opt-in crash reports | FR-SEC-08 | T-003 | TC-FR-SEC-08-* pass |
| T-309 | Profile switcher outside Settings: footer chip with popover, Profiles menu in the menu bar | FR-SET-10 | T-307 | TC-FR-SET-10-04 passes |

## Stage 4. P2 features (may move after 1.0.0)

| Task | Work | Refs | Depends on | Done when |
|---|---|---|---|---|
| T-401 | Confirm before closing many tabs | FR-TAB-17 | None | TC-FR-TAB-17-* pass |
| T-402 | Export and import backup | FR-SET-12 | None | TC-FR-SET-12-* pass |
| T-403 | Network diagnosis | FR-ERR-04 | T-007, T-102 | TC-FR-ERR-04-* pass |
| T-404 | Password manager | FR-SEC-07 | T-008, T-307 | TC-FR-SEC-07-* pass |

## Stage 5. Release readiness

| Task | Work | Refs | Depends on | Done when |
|---|---|---|---|---|
| T-502 | Performance on Apple Silicon and the macOS 14 matrix | NFR-PERF-01..03, NFR-PLAT-01 | Stage 2 | Results in 06 |
| T-503 | Open-source readiness: license, README, contributing guide, secret and personal data scan | NFR-OSS-01 | T-001, T-501 | Checklist passes |
| T-504 | Security and privacy checks | NFR-SEC-01, NFR-SEC-02 | Stage 3 | `cargo audit` clean; no idle traffic without opt-in |
| T-505 | VoiceOver, keyboard and manual UI pass | NFR-A11Y-01, 05 | Stages 1 to 3 | No S1 or S2 UI defects open |
| T-506 | Developer ID signing and notarization | NFR-DIST-01 | T-501 to T-505, T-507 | Clean install on a fresh account |
