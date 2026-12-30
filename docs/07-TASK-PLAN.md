# Lethe Browser — Task Plan

> **Naming:** the product is **Lethe**: `lethe-*` crates, `lethe://`, `Lethe.app` and `LETHE_*`. The profile lives in `Lethe/` (database `lethe.db`); support for profiles, schemes and variables of the former name was removed on 2026-12-09. The bundle identifier is `app.lethebrowser.Lethe`. The Figma variable collection keeps its original name.

Version: 1.0.0 | Date: 2026-12-24 | Owner: Kay | Status: Stages 0 to 4 built; release readiness (stage 5) open
Related: 02-PRD.md (requirements), 04 and 05 (test cases), 06-PROGRESS-TRACKER.md (status)

This plan gives the order of the M5 work. The Status column is a summary asked for by Kay on 2026-12-10; evidence and detail stay in 06. No dates or effort estimates are set. "Done when" always includes: listed test cases in 04/05 pass and the tracker row is updated.

Status words: **Done** = decision, spike or measurement finished. **Built** = code and automated checks pass, but the manual test cases in 04/05 have not been run, so "Done when" is not yet met. **Partial** = the named part is missing. **Not started** = no work yet.

## Stage 0. Decisions and spikes
These unblock later tasks and can run alongside stage 1.

| Task | Work | Refs | Unblocks | Done when | Status 2026-12-10 |
|---|---|---|---|---|---|
| T-001 | Choose license and public repository | B-09, OD-11, OD-12 | T-304, T-503 | Both recorded in 01 | Done: MPL-2.0, GitHub under Kay's account (address not set) |
| T-002 | Write the privacy policy or remove the acceptance sentence | B-16, OD-18, DD-22 | T-105 | Figma and 01 match the choice | Done: `PRIVACY.md` written, not legally reviewed |
| T-003 | Decide crash report destination | B-13, OD-17 | T-308 | Recorded in 01 | Done: by email |
| T-004 | Decide 404 behaviour and main brand message | B-12, OD-13, OD-15 | T-104 | Recorded in 01 | Done |
| T-005 | Decide the "Automatically update Lethe" default; add Skip to Welcome | DD-17, DD-21 | T-105, T-108 | Figma updated; GAP-22, GAP-25 closed | Done |
| T-006 | Spike: per-tab memory and CPU | B-11 | T-302 | Feasibility written in 03 | Done (macOS 14 not run) |
| T-007 | Spike: certificate detail and network checks | B-15 | T-103, T-403 | Feasibility written in 03 §5.5a | Done (macOS 14 not run) |
| T-008 | Spike: password save and autofill | B-14 | T-404 | Feasibility written in 03 | Done (macOS 14 not run) |

## Before Stage 1. Lethe rebrand and native window controls

| Task | Work | Refs | Depends on | Done when | Status 2026-12-10 |
|---|---|---|---|---|---|
| T-501 | Rename code and assets to Lethe and remove all support for the former name (profile directory, database, scheme, environment variables). Bundle identifier `app.lethebrowser.Lethe`. | NFR-DIST-02, B-10 | Baseline approval | Identity and brand tests in 04/05 pass | Built. Left: repository still named `cora`, Dock/About comparison |
| T-507 | Native macOS window controls. Closing the last window quits Lethe at once (B-17 decided 2026-12-10: keep the built behavior; no code change, no Dock reopen). Align again with the top address bar when T-303 ships. | FR-MENU-06, B-17 | T-501 phase approval | Native functional/UI tests in 04/05 pass; the Dock reopen case TC-FR-MENU-06-04 is N/A (B-17) | Built. Manual cases not run |

## Stage 1. Rework of built features

| Task | Work | Refs | Depends on | Done when | Status 2026-12-10 |
|---|---|---|---|---|---|
| T-101 | Shared error page template: text column and detail rows | PRD 13.3, 03 §5.5a | None | TC-UI-ERROR-LAYOUT-01..03 pass | Built. Manual cases not run |
| T-102 | Offline and crashed-tab pages on the template | FR-ERR-01, FR-ERR-03 | T-101 | TC-FR-ERR-01-*, -03-* pass | Built. Manual cases not run |
| T-103 | Certificate page on the template | FR-SEC-05 | T-101, T-007 | TC-FR-SEC-05-* pass | Built. Manual cases not run |
| T-104 | Unreachable and not-found pages; Search instead | FR-ERR-02 | T-101, T-004 | TC-FR-ERR-02-* pass | Built. Manual cases not run |
| T-105 | Onboarding Privacy step | FR-ONB-01 | T-002, T-005 | TC-FR-ONB-01-* pass | Built. Manual cases not run |
| T-106 | Sidebar Cmd+S; Save page Cmd+Shift+S | FR-TAB-08 | None | TC-FR-TAB-08-* pass | Built. Manual cases not run |
| T-107 | Clear data dialog with time range | FR-HIS-03 | None | TC-FR-HIS-03-* pass | Built. Manual cases not run |
| T-108 | Google as default engine; About shows the Rust architecture | FR-SET-04, FR-SET-07 | T-005 | TC-FR-SET-04-*, -07-* pass | Built. Manual cases not run |

## Stage 2. Light with many tabs (P0)

| Task | Work | Refs | Depends on | Done when | Status 2026-12-10 |
|---|---|---|---|---|---|
| T-201 | Record the memory baseline with 40 tabs, before tab sleep | NFR-PERF-04 | None | Numbers written in 06 | Done: about 1.06 GiB with 40 fixture tabs |
| T-202 | Time-based tab sleep, never losing form input | FR-TAB-13 | T-201 | TC-FR-TAB-13-* pass | Built. Manual cases not run |
| T-203 | Sleep exceptions and localhost | FR-TAB-14 | T-202 | TC-FR-TAB-14-* pass | Built. Manual cases not run |
| T-204 | Performance settings | FR-SET-09 | T-202, T-203 | TC-FR-SET-09-* pass | Built. Manual cases not run |
| T-205 | Measure again and set the memory target | NFR-PERF-04 | T-204 | Target recorded in 02 and 06 | Done: target <= 150 MB, measured about 123 MB; fixtures only |

## Stage 3. P1 features

| Task | Work | Refs | Depends on | Done when | Status 2026-12-10 |
|---|---|---|---|---|---|
| T-301 | Archived tabs with search and empty state | FR-TAB-16 | T-202 | TC-FR-TAB-16-* pass | Built. Manual cases not run |
| T-302 | Task manager | FR-TAB-15 | T-006, T-202 | TC-FR-TAB-15-* pass | Built. Manual cases not run; current window only |
| T-303 | Top address bar (now the only layout, also with the sidebar hidden; position setting removed 2026-12-10) and Show full URL | FR-NAV-09, FR-SET-14 | None | TC-FR-NAV-09-*, FR-SET-14-* pass | Built. Manual cases not run |
| T-304 | About links: source, bug report, contribute | FR-SET-13 | T-001 | TC-FR-SET-13-* pass | Built. Manual cases not run; repository address to confirm |
| T-305 | Import progress, success and failure | FR-ONB-02 | T-105 | TC-FR-ONB-02-* pass | Built. Manual cases not run; no Cancel button |
| T-306 | Downloads settings | FR-SET-11 | None | TC-FR-SET-11-* pass | Built. Manual cases not run |
| T-307 | Profiles | FR-SET-10 | None | TC-FR-SET-10-* pass | Built. Manual cases not run |
| T-308 | Opt-in crash reports | FR-SEC-08 | T-003 | TC-FR-SEC-08-* pass | Partial: project email address not set, so the draft has no recipient |
| T-309 | Profile switcher outside Settings: footer chip with popover, Profiles menu in the menu bar | FR-SET-10 | T-307 | TC-FR-SET-10-04 passes | Built. Manual cases not run |

## Stage 4. P2 features (may move after 1.0.0)

| Task | Work | Refs | Depends on | Done when | Status 2026-12-10 |
|---|---|---|---|---|---|
| T-401 | Confirm before closing many tabs | FR-TAB-17 | None | TC-FR-TAB-17-* pass | Built. Manual cases not run |
| T-402 | Export and import backup | FR-SET-12 | None | TC-FR-SET-12-* pass | Built. Manual cases not run |
| T-403 | Network diagnosis | FR-ERR-04 | T-007, T-102 | TC-FR-ERR-04-* pass | Built. Manual cases not run (needs the network off) |
| T-404 | Password manager | FR-SEC-07 | T-008, T-307 | TC-FR-SEC-07-* pass | Built. Manual cases not run |

## Stage 5. Release readiness

| Task | Work | Refs | Depends on | Done when | Status 2026-12-10 |
|---|---|---|---|---|---|
| T-502 | Performance on Apple Silicon and the macOS 14 matrix | NFR-PERF-01..03, NFR-PLAT-01 | Stage 2 | Results in 06 | Partial: warm start, idle memory and UI timing measured. Left: cold start, 60 fps animation, macOS 14 |
| T-503 | Open-source readiness: license, README, contributing guide, secret and personal data scan | NFR-OSS-01 | T-001, T-501 | Checklist passes | Partial: files in place, no secrets found, third-party notices shipped. Left: git history holds the author email and an old home path |
| T-504 | Security and privacy checks | NFR-SEC-01, NFR-SEC-02 | Stage 3 | `cargo audit` clean; no idle traffic without opt-in | Partial: `cargo audit` clean, no idle socket in 60 s. Left: proxy check TC-NFR-SEC-02-01 |
| T-505 | VoiceOver, keyboard and manual UI pass | NFR-A11Y-01, 05 | Stages 1 to 3 | No S1 or S2 UI defects open | Partial: control names and contrast checked. Left: VoiceOver, keyboard and manual pass by a person |
| T-506 | Developer ID signing and notarization | NFR-DIST-01 | T-501 to T-505, T-507 | Clean install on a fresh account | Not started: needs Apple Developer credentials |

## Work done outside the task list (2026-12-10)
All on branch `feat/lethe-1.0.0`, not pushed. Defects are in 06 section 9.

| Work | Result |
|---|---|
| Requirement audit against the code | Found rows marked done that were not; recorded as DEF-02 to DEF-20 |
| DEF-02 to DEF-04 (S1) | Camera, microphone and location prompts; Block works; Clear data uses the active profile |
| DEF-05 to DEF-14 (S2) | Real downloads, update check, search engine on New Tab, HTTP warning, private window traces, print, speaker icon, sleep after audio, mute |
| One address layout everywhere | Toolbar on the content card, also with the sidebar hidden (`a2fd1c9`) |
| DEF-15 | Certificate details in Site info |
| DEF-16, DEF-20 | Split view: draggable divider, click to focus a pane, narrow-window message |
| DEF-17 | Update banner and daily opt-in check (no release repository named yet, so no request is made) |
| DEF-18 | History import from Chrome, Arc and Safari, off by default |
| DEF-21 | Sites showed old pages: tabs now send Safari's user agent (reported by Kay) |
| DEF-19 | Background tabs sleep under memory pressure |
| NFR-PERF-02 | Tab switch and palette opening measured with `perf_verify` |
| Docs and Figma | PRD, architecture, test plans, tracker and the Figma page `lethe` match these changes |
| Checks at `09f62a6` | 136 unit tests (1 ignored) and 144 harness checks pass; local bundle built |
| Third-party license notices | In About, in the bundle and checked by `scripts/check.sh` (`d6c4756`) |
| Version 1.0.0 | Crates and bundle (`c18ca6e`) |
| Findings in 08 (display and use) | Saved site icons (`f95d2da`), white page background (`3942f71`), sleeping tab mark (`a1f7b39`), faster first palette (`a22b465`), sidebar frames measured (`0535719`) |
| Findings in 08 (technical) | Audio detection checked (`68d0439`), gentler memory pressure rule (`3fe7116`), real Chrome history import tried, harnesses made steadier (`375c411`, `c6ece23`), test data moved to the Trash |
| Former name | Cora app bundle and data moved to the Trash |
| Lighter browser | Hovered-link polling only when needed (`b1ea311`), at most four background tabs awake (`272bf0f`), compared with Chrome, Safari and Twig (see 06) |
| Default browser and import | Import from every browser on the Mac or a file (`3ef17c8`); "Make default" asks macOS, HTML files open (`52744fe`); Bookmarks button in the sidebar (`31cfab2`) |
| Bookmarks and pins | Nested folders and a restore choice (`0722b1a`, `f6fc8c5`), bookmark tree in the sidebar (`e8b2718`), pins that survive closing (`b3d9f4d`), import by browser profile (`898c5da`), remove empty folders (`14cf11d`) |

## Adjustments (08)
U-08 to U-27 live in 08-ADJUSTMENTS.md, which holds their status. Open on 2026-12-24: U-19 (spike done, Extensions page not built), U-13, U-20, U-21 and U-25 (built, a person still has to check them).

## Remaining work

| Order | Work | Who |
|---|---|---|
| 1 | Run the manual test cases in 04 and 05 on the local bundle, including VoiceOver and keyboard (T-505) | Kay |
| 2 | Name the public repository and set `LETHE_RELEASE_REPO`; give the project email address for crash reports (T-304, T-308) | Kay, then implementer |
| 3 | Decide what to do with the author email and old home path in git history, then push (T-503) | Kay |
| 4 | Measure cold start and macOS 14; run the proxy check (T-502, T-504) | Kay for `sudo purge` and a macOS 14 machine |
| 5 | Developer ID signing and notarization (T-506) | Kay (Apple credentials) |
