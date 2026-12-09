# Lethe Browser — Progress Tracker

> **Naming:** the product is **Lethe** (formerly Cora): `lethe-*` crates, `lethe://`, `Lethe.app` and `LETHE_*`. New profiles use `Lethe/`; existing profiles keep `Cora/`. The bundle identifier `app.corabrowser.Cora` and Figma variable collection `Cora` are retained.

Last updated: 2026-12-09 (Lethe rebrand verified in part; native window work not started)
Related: 02-PRD.md (scope, IDs), 04-TEST-PLAN-FUNCTIONAL.md, 05-TEST-PLAN-UIUX.md, 03-TECH-ARCHITECTURE.md, 07-TASK-PLAN.md

Status legend: `TODO` not started | `DOING` in progress | `BLOCKED` waiting (state why) | `DONE` implemented and its P0 TCs pass | `DROPPED` removed from scope (state why)
Design status legend: `NONE` no Figma | `DRAFT` Figma exists, audit defects open | `READY` design signed off
Test status legend: `-` not run | `PASS` | `FAIL` | `PART` some TCs pass

## 1. Dashboard

Counts are produced by `docs/tools/tracker_stats.py` (run it; do not edit by hand).

| Metric | Value |
|---|---|
| Overall phase | M5 version 1.0.0 scope update: TODO. M0–M4 baseline suites re-verified on 2026-12-09; manual QA and signing pending |
| Active milestone | M5 (new requirements, rename to Lethe, open-source readiness) |
| FR rows | 81 (P0 33, P1 38, P2 10); 1 DROPPED (FR-ADV-02), 80 active |
| NFR rows | 13 |
| FR DONE | 54; TODO 26 (`FR-SEC-07`, 16 added 2026-12-08/09, 9 reopened for rework: FR-TAB-08, FR-ERR-01, -02, -03, FR-SEC-05, FR-ONB-01, FR-HIS-03, FR-SET-04, FR-SET-07) |
| Spikes (M0) | Closed 2026-12-05 with ADR fallbacks in 03 §9.1 |
| Open blockers and decisions | Unsigned dry-run `.app` bundle ready (`scripts/package_release.sh`); Developer ID signing/notarization (`NFR-DIST-01`), Apple Silicon perf/RAM/macOS 14 hardware matrix, VoiceOver/manual UI QA, and P2 `FR-SEC-07` Keychain form autofill remain open. |

## 2. Milestones

| ID | Milestone | Scope | Target date | Status | Exit criteria |
|---|---|---|---|---|---|
| M0 | Foundation | Install Rust toolchain (done), git repo (done), workspace skeleton (done), window + WebView, CI, 6 spikes S1-S6 from 03-TECH-ARCHITECTURE.md section 9 | 2026-12-05 | DONE | All spikes run; ADR-001 and ADR-002 confirmed with fallbacks in 03 §9.1 |
| M1 | Core browsing | NAV basics, TAB basics, FIND, ERR, FR-SEC-05, native menu | 2026-12-05 | DONE (auto/E2E) | All 12 M1 FRs implemented (`cf4292f`..`af1addc`); 28 unit tests + 17/17 `m1_verify` E2E pass; manual UI walkthrough pending |
| M2 | Sidebar + palette | Pinned, context menu, collapse/peek, command palette, new tab page | 2026-12-05 | DONE (auto/E2E) | All 14 M2 FRs + DS-01..16 implemented (`0a93ae1`..`1f23cc0`); 38/38 unit + 11/11 `m2_verify` E2E pass; manual UI walkthrough pending |
| M3 | Data + privacy | History, bookmarks, downloads, site info, permissions, settings, session restore | 2026-12-06 | DONE (auto/E2E) | All 28 M3 FRs implemented (`2782f30`, `ca9b71a`); `cora-store`/settings/blocker/menu unit tests + `m3_m4_verify` E2E pass; manual QA pending |
| M4 | Polish + release | Onboarding, private window, split view, tab overview, PiP, a11y, signing/notarization | 2026-12-06 | DONE (auto/E2E) | 9/10 active M4 FRs (`ca9b71a`, `b36a411`) + unsigned `Cora.app` release bundle pass; `FR-SEC-07` P2 autofill, Developer ID signing/notarization, and hardware/VoiceOver QA pending |
| M5 | 1.0.0 scope update | FR-TAB-13..17, FR-SET-09..13, FR-ONB-02, FR-ERR-04, FR-NAV-09, FR-SET-14, FR-SEC-07, FR-SEC-08, rework of 9 FRs (order in 07-TASK-PLAN.md), NFR-PERF-04, NFR-OSS-01, NFR-DIST-02, FR-MENU-06 | not set | TODO | New P0 FRs pass; memory baseline recorded; GAP-15..26 closed |

Dates stay "not set" until M0 spikes finish; do not guess dates.

## 3. Pre-build workstreams (completed so far)

| ID | Task | Status | Evidence |
|---|---|---|---|
| W-01 | Figma tokens: variable collection `Cora` (32 vars), 6 text styles | DONE | Figma file o58WEkUowypEyP3zud1UU5, page Design System |
| W-02 | Figma icon set: 70 Lucide icons as components | DONE | frame `Icons` |
| W-03 | Figma base components (buttons, tab, pinned tab, address bar) | DONE | frame `Components` |
| W-04 | Figma screens: Core (5), Panels (9), Advanced (9), Settings (10) | DONE (DRAFT quality, see design gaps) | 4 sections on page Design System |
| W-05 | Frame layout cleanup (no overlaps) | DONE | verified by script, 0 overlaps, 0 broken instances |
| W-06 | Logo exploration (retired, all exploration frames deleted from Figma) | DONE | superseded by W-07 |
| W-07 | Final logo `cora-crescent` applied in Figma: components `Brand/Symbol|Wordmark|Logo|AppIcon`, board `Logo`, old logos removed, all icon instances replaced | DONE | Figma page Design System, frame `Logo`; assets in `cora-browser/cora-crescent/` |
| W-08 | Design audit defects fix (see section 5) | DONE | DD-01..DD-09 fixed in Figma 2026-12-03/04; `check.sh`-style audit: 0 overlaps, 0 broken instances, 8 app icon instances centered |
| W-09 | Documents: PRD | DONE | 02-PRD.md |
| W-10 | Documents: BRD, TRD, test plans, tracker | DONE (drafts, pending Kay review) | 01, 03, 04, 05, 06 |
| W-11 | Hermes tooling: figma-console MCP fixed (cache npm clean, v2.5.1) | DONE | hermes mcp test passes |
| W-12 | Font switched SF Pro -> SF Pro Rounded to match wordmark (6 `Cora/*` text styles, 1002 texts) | DONE | Typography frame header updated |
| W-13 | git init (branch main), local identity (`iarakha <indra.rakha16@gmail.com>`) | DONE | 17+ commits, one per task (see section 3b) |
| W-14 | Rust 1.100.1 installed via rustup (minimal profile + rustfmt + clippy); Cargo workspace skeleton: 4 crates, `rust-toolchain.toml`, `.gitignore`, `scripts/check.sh`; `cora-core::resolve_input` has 1 unit test; `scripts/check.sh` (fmt, clippy -D warnings, test) passes | DONE | `Cargo.toml`, `crates/*`; wry/tao pinned in W-16 |
| W-15 | Figma: frame `Error · Tab crashed` (FR-ERR-03); AI panel frame, Summarize text and sparkles icon removed (DD-09); token `color/border/control #6C6C70` applied to 30 form-control sources; set `color/hc/*` added for increased contrast (Starter plan allows 1 mode, so a second mode is impossible); content card radius 14/16 -> `radius/lg` 12 bound to variable (GAP-09 recommended default) | DONE | Design System page, UI · Advanced; icons 70 -> 69 |
| W-16 | Spike S1 (log evidence, no screenshots): tao 0.38.0 + wry 0.58.2 (pinned `=`); 2 child WebViews via `build_as_child`; `cora://chrome/index.html` custom protocol served and loaded in sidebar; `window.ipc.postMessage` works; example.com loaded (`probe title=Example Domain`); programmatic resize to 1000x700 and 1400x900 fires `Resized` and `set_bounds`; clean exit 0; no unsafe. Release binary 2.6 MB. Cold start (sidebar Finished) by subagent: 1409 / 478 / 757 ms; lead rerun first launch after build: 1994 ms. Peak RSS ~85-89 MB main process. NOT proven: visible render, resize flicker (no Screen Recording permission), macOS 14, true first paint (Finished is a proxy), content has no `window.ipc` (S3). Cold-start target 1.0 s not shown on first launch | PARTIAL | `crates/cora-app`, `crates/cora-platform-macos`; ADR-001/002 not yet confirmed |
| W-17 | Spike S4: SQLite session persistence (5 unit tests, 20/20 process-kill checks) and live WKWebView restore, including all four deferred tabs on first activation. See §3a for evidence and remaining gaps. | PARTIAL | `crates/cora-store`, `scripts/s4_kill.sh`, `crates/cora-spikes/examples/s4_cross_process.rs` (`db88d85`) |
| W-18 | Spike S2 (tabs as child WebViews; `crates/cora-spikes/examples/s2_tabs.rs`): 10 child WebViews via `build_as_child` + `set_visible`/`set_bounds`. 100 round-robin switches, latency to rAF ack: subagent p95 17.8-25.3 ms (median 14-15), lead rerun min 0.6 / median 16.3 / p95 33.3 / max 82.1 ms (target p95 <= 100 ms: PASS). State preserved after 100 switches (scroll + typed input, 3 tabs). Reparent: wry has NO macOS API; works via raw `removeFromSuperview`/`addSubview` on `WebViewExtMacOS::webview()` (window, bounds, scroll, input OK). RSS leak criterion FAIL as measured: main process +99.8% vs base on lead run (subagent +280% to +730%); plateaus across 3 cycles (looks like one-time WebKit init, not per-tab growth, but not proven). 10 tabs = ~270-330 MB WebKit RSS system-wide (13-14 processes). One unexplained missed rAF ack in 1 of ~9 runs. NOT proven: compositor present/flicker, focused window, real pages | PARTIAL | RESULT: FAIL on leak criterion only; fallback per doc 03: explicit removeFromSuperview + drop delegates (already done); needs longer soak. FR-TAB-05 feasible with unsafe AppKit in `cora-platform-macos` |
| W-19 | Spike S5 (downloads; `s5_download.rs`): started/complete/no-overwrite (`dup (1).txt`)/cancel at ~52% with resume data (7123 B)/progress via `WKDownload.progress` (23-40 samples, monotonic)/resume with Range header, 50 MB byte-exact/quarantine `com.apple.quarantine` set natively by WebKit on 4/4 files (set_by_us=0). Lead reran: PARTIAL, same checks pass. FINDINGS: pause is not public API (FR-DL-01 partial: ship cancel + resume-from-data); wry gives no completed path on macOS (compute in started handler); wry only starts a WKDownload for `<a download>` clicks, plain navigation to an attachment hangs; `download_did_finish` unwraps nil `originalRequest` for resumed downloads and aborts (spike swizzles it; real build must patch wry or own the WKDownload delegate); cancel emits no completed callback | PARTIAL | ADR needed: own download delegate in `cora-platform-macos` |
| W-20 | Spike S6 (`s6_find_private.rs`): FIND PASS (lead 3 runs): wry has no find API; `WKWebView.findString:withConfiguration:` via objc2 works; case-insensitive 30 matches, case-sensitive 20; n-of-m from injected script matches WebKit distinct count; next/prev/wrap ok. PRIVATE PASS: `with_incognito(true)` = nonPersistent data store; after close 0 cookie/host:port hits in `~/Library/{WebKit,Caches,HTTPStorages,Cookies}`; control (normal webview) 2 cookie + 3 host:port hits, so the check is meaningful. CERT PARTIAL (not built): wry has no auth-challenge hook, load of `expired.badssl.com` gives no error page; needs custom `WKNavigationDelegate` (didReceiveAuthenticationChallenge, didFailProvisionalNavigation) in `cora-platform-macos`. NOT proven: cert page, proceed-once-per-host flow, macOS 14, residue outside Library | PARTIAL | find + private fit ADR; cert flow needs M1 delegate |
| W-21 | Spike S3 (`crates/cora-spikes/examples/s3_ipc.rs`): on macOS 26.7.1, chrome IPC callback ran on the main thread; 3 batches of 200 round trips, p95 1 ms (target ≤5 ms). rAF ≈60 fps during resizing (not compositor FPS). DOM and AppKit hit tests select the expanded chrome overlay. Content fixture exposes neither IPC object; CSP blocked inline JS and eval; URI guard rejected the HTTP fixture | PARTIAL | Real click and Esc not tested (`AXIsProcessTrusted=false`); macOS 14 untested. ADR-002 remains open; no measured latency or hit-test failure requiring fallback B |
| W-22 | Figma 1.0.0 revision: version text, new screens in `UI · v1.0.0 Tambahan`, text styles renamed `Lethe/*` | DONE (conflicts open, DD-10..16) | Figma page `lethe`; version-history point saved before the revision |
| W-23 | Docs 01–06 updated for 1.0.0 | DONE (pending Kay review) | originals in `docs/_backup-2026-12-08/` |

### 3a. M0 spike status (docs/03 section 9)

| Spike | Result | Passed | Open / NOT proven | Task |
|---|---|---|---|---|
| S1 window + WebView | PARTIAL | window + 2 child WebViews, `cora://` protocol, ipc, example.com loaded, resize via `set_bounds`, release 2.6 MB | first-paint 1.0 s target (first launch 1409-1994 ms), macOS 14. Screen-recorded rerun 2026-12-04 (ffmpeg avfoundation 30 fps, 1280 px): window, sidebar and example.com visibly rendered, content fills window after resize 1000x700 -> 1400x900, aligned, no white/black flash across ~200 frames. One transient frame (window grew, empty dark strip below content) for ~1 frame; not a crash. Visual check by vision model plus frame brightness stats, not a human review | W-16 |
| S2 tabs | PARTIAL | switch p95 18-33 ms (<=100), state kept, reparent via raw AppKit | RSS after close +99.8% (criterion <=10%: FAIL; plateau, needs soak), one missed rAF ack | W-18 |
| S3 chrome IPC | PARTIAL | RTT p95 1 ms (<=5), rAF 60 fps, overlay hit test, content has no `window.ipc`, CSP, origin guard | real click/Esc (`AXIsProcessTrusted=false`), compositor FPS, macOS 14. Rerun 2026-12-04, 9 runs of the release binary: 5 gave ANIM-CADENCE PASS/PARTIAL (rAF 59-60 fps with set_bounds, overlay hit test PASS), 4 FAILED (3x `TIMEOUT` stuck in `AnimBase`/`AnimBounds`, 1x rAF stall with max gap 9887 ms). FLAKY: S3 is NOT stable. In the one failing run that was screen-recorded, the spike window was not visible (another app in front); in 3 later recorded runs the window was visible and all 3 passed, but an `osascript` activate attempt did not prevent 2 of 3 failures, so the occlusion/rAF-throttling cause is a hypothesis, not proven. RTT p95 1 ms in 8 of 9 runs (one cold run p95 6 ms, max 90 ms: FAIL vs target 5 ms). Follow-up batch (30 sequential runs, 20 s autoexit, binary with an extra `win.set_focus()` at startup, since reverted): 14 TIMEOUT (`NOT-PROVEN`), 12 PASS, 2 PARTIAL, 2 FAIL; RTT PASS in 30/30. Failures are clustered, not random: run order `TTTTTTTT.TTTTTT...............` (T = TIMEOUT). So `set_focus()` did not fix it, and the cause looks environmental (display just woken at 15:04, window/Space/occlusion state) but is NOT proven. Earlier batches without the recording: 10 runs gave 2 TIMEOUT, 25 runs gave 0. A run that looked like a failure (fps 57, `vis=visible`) was an ordinary PARTIAL from set_bounds jitter, not a stall. Treat S3 ANIM-CADENCE as unreliable until a run reports `document.visibilityState` and window occlusion at the moment of a stall. Needs root-cause before ADR-002 can close. Diagnostic run (40 runs, `win_diag` added to the TIMEOUT line): 34 PASS, 4 PARTIAL, 2 TIMEOUT. Both TIMEOUTs (runs 0 and 11) reported the identical window state `occlusion=8192 (visible-bit=false) isVisible=true key=false main=false activeSpace=false`: AppKit did not count the window as visible and it was not on the active Space. This supports the rAF-throttling-by-occlusion hypothesis, but only 2 samples and no passing-run control (win_diag is only logged on TIMEOUT), so still NOT proven. Likely trigger: window opened on a different Space than the one in use (e.g. a fullscreen app). Next: log `win_diag` for every run to compare PASS vs TIMEOUT; mark TIMEOUT with `visible-bit=false` as invalid-environment instead of FAIL. Control batches (2 x 60 runs, `S3 WINDIAG` printed at animation start of every run, plus window state at stall in batch 2). Batch 1: visible-bit=false at start 7 runs / 6 TIMEOUT; visible-bit=true 53 runs / 5 TIMEOUT (Fisher exact one-sided p ~ 6e-5). Batch 2: 10 TIMEOUT, 9 with visible-bit=false at stall time (6 occluded from the start, 3 visible at start then occluded), 1 occluded at start but visible at stall; no TIMEOUT was visible throughout. So TIMEOUT is strongly tied to window occlusion (batch 2: 9 of 10 stalls occluded at stall time; batch 1 did not sample state at stall time) but NOT proven causal: no state sample at the end of passing runs, and 5 batch-1 TIMEOUTs were visible at the start sample. Separately 5 FAIL (2 in batch 1, 3 in batch 2) happened with a visible window and are unexplained; the 15-run check showed one more FAIL (cause not captured) and 40 further reruns showed none. Spike now reports a TIMEOUT with `visible-bit=false` as `NOT-PROVEN` ("ENV-INVALID window occluded", exit 0) instead of FAIL; 8 of 8 such TIMEOUTs in a 15-run check took that path. This is reclassification, not a fix: S3 ANIM-CADENCE still needs a visible window. ADR-002 stays open | W-21 |
| S4 session restore | PARTIAL | SQLite kill -9 20/20; live WKWebView URL/history/scroll restore; all four deferred tabs verified on first activation (`db88d85`) | Consistent end-to-end ≤1 s, production UI integration, power loss, 500 ms debounce, store thread; form values did not restore | W-17 |
| S5 downloads | PARTIAL | start, progress, complete, cancel + resume, no overwrite, quarantine native | pause (not public API), wry abort on resumed downloads (needs own delegate) | W-19 |
| S6 find/private/cert | PARTIAL | find 20/30 matches, private no residue (control shows residue) | cert error page + proceed-per-host (needs custom `WKNavigationDelegate`) | W-20 |

M0 exit rule (doc 03 section 9): all spikes pass or each failure has an accepted fallback in ADR text. **CLOSED 2026-12-05:** accepted fallbacks and deferrals recorded in `docs/03-TECH-ARCHITECTURE.md` §9.1 (S1 baseline accepted for MVP, S2 steady-state soak, S3 Option A into M1, S4 lazy restore without form values, S5 no pause / M3 delegate, S6 M1 `WKNavigationDelegate`, macOS 14 check deferred to CI/M4).

Follow-up (2026-12-04, release builds): S3 animation cadence passed in 4/5 runs (60.0–60.3 fps with `set_bounds`); one occluded run timed out (`NOT-PROVEN`). All five overall results were PARTIAL, with real click/Esc still unverified. No visible-window failure reproduced. S2 completed the main scenario plus 30 extra create/close cycles. Main-process RSS after close was 78,160 KB at sample 1, 54,848 KB at sample 10, 54,960 KB at sample 20, and 56,736 KB at sample 31. No sustained growth evident in this run, but final RSS was +488.1% vs the pre-WebKit baseline, so the existing ≤10% criterion still FAILS. Extra cycles did not repeat tab switching or reparenting; this does not rule out leaks in those paths.

S2 repeatability check: both follow-up runs stopped before the first of 100 switches (`no ack from tab 0 in 5s`), so neither produced a teardown RSS sample. The reported −100% was a missing-sample artifact, corrected in `2ac441c`. Neither repeatability run yielded data comparable to the completed 30-cycle soak. A debug rerun and a rerun under `caffeinate -di` both reproduced the first ACK timeout; tabs 0–2 reported `document.visibilityState=hidden`, versus `visible` in the completed soak. Keeping the display awake did not resolve it. In a later three-run release batch, one run timed out on the first ACK with `visible-bit=false` and `activeSpace=false` at all four retries and at timeout. The other two reached teardown but failed the existing RSS criterion (+533.7% and +442.3% vs baseline). The visibility evidence applies to the captured timeout, not every historical failure; the RSS issue remains separate. Separately, `cargo test -p cora-store` passed all 5 S4 unit tests; that rerun did not cover live WKWebView restoration.

S4 live WebView follow-up: `cargo run -p cora-spikes --example s4_interaction_state` captured a 784-byte `WKWebView.interactionState` blob and loaded it byte-for-byte after reopening SQLite. A fresh WebView restored `/p2`, two history entries (`canGoBack=true`), and `scrollY=700`; the input value was empty. Single-tab, in-process proof only; full relaunch, five-tab/pin restoration, and timing remain unverified in this probe.

S4 cross-process follow-up: `cargo run -q -p cora-spikes --example s4_cross_process` verified the save child exited by SIGKILL after saving a 784-byte blob. A fresh process reopened SQLite and restored `/p2`, two history entries (`canGoBack=true`), and `scrollY=700`; the input was empty. Still one tab. The probe polls for restored state instead of using a fixed sleep. Four single-tab runs measured 253–468 ms from the start of WebView restore (431 ms on independent rerun), excluding process startup. Five-tab follow-up: the functional probe passed the initial run and all three verification runs after SIGKILL, restoring order, two pins, active tab, distinct URLs, history and scroll. Form values did not restore. The initial WebView restore measured 802 ms, but one verification run took 2,369 ms (excluding process startup, SQLite open and window creation), so the 1 s target is not consistently met. Five subsequent release runs passed: active tab ready in 599–730 ms, all five in 689–794 ms. These timings exclude process spawn, SQLite load and window creation. End-to-end release timings (from before restore process spawn to verified state, including SQLite/window startup and polling, excluding teardown) were 1,351, 853, 1,144 and 992 ms. Functional checks passed in all four; only two met the 1 s timing target. Form values did not restore; S4 remains PARTIAL.

S2 release soak repeat: both runs completed the initial scenario plus 10 extra create/close cycles without ACK timeouts. Post-close main-process RSS fell from 67,856 to 52,000 KB and from 67,680 to 51,088 KB; neither run showed sustained growth over those cycles, but the original pre-WebKit RSS criterion still failed (+441.7% and +432.2%). This does not cover repeated switching or reparenting. The diagnostic in `282bed9` compares only the extra cycles. Two three-cycle runs showed opposite changes (+3,520 KB and −10,384 KB); both failed the original cold-baseline criterion (+539.5% and +370.0%). Do not treat this diagnostic as a replacement gate.

S1 benchmark follow-up (`c2d808e`, release, one `about:blank` tab): five launches sampled near 10 s gave 74.50–76.49 MB physical footprint (median 75.64 MB); five separate launches sampled near 60 s gave 74.49–75.48 MB (median 75.39 MB). Each sum includes Cora and four new WebKit PIDs identified by before/after process lists. This is a proxy: chrome and blank-content helpers were not isolated, and these are separate batches, not paired measurements of idle growth. No formal NFR-PERF-03 pass claimed.

S4 release A/B: interleaved eager and `S4X_LAZY=1` runs passed 3/3 per mode. Median active-tab readiness from WebView restore start: 441 ms eager, 309 ms lazy. `S4X_DEFER=1` restored one deferred tab's URL, history and scroll on first activation in 252–282 ms (3/3). A separate six-run release batch with `S4X_MEASURE=1` found median main-process physical footprint of 23,954,392 bytes eager versus 22,692,800 lazy, and WebContent footprint of 72,944,904 bytes (five processes) versus 21,234,312 (one process). GPU/Networking helper ownership was not verified. These are fixture results at each mode's verification point, not total browser RAM or a production performance guarantee. S4 remains PARTIAL.

S4 deferred follow-up (`db88d85`): `S4X_DEFER=1` verified URL, history and scroll for all four inactive tabs after `SIGKILL`, including two pinned tabs. Independent release run: tabs 0/1/2/4 took 252/252/253/279 ms respectively from WebView build to verified state. After dropping those four WebViews, the active tab re-verified in 25 ms. Eager and lazy + footprint regression runs also passed. The probe does not verify production UI behavior or memory reclamation after release. S4 and M0 remain open.

S4 headless writer follow-up (`57c3e2b`): 10/10 release runs committed the latest of five queued snapshots once after the trailing 500 ms debounce (observed at 560.3–591.4 ms), then committed one pending snapshot on graceful shutdown. Five `cora-store` regression tests passed. Production event wiring, abrupt termination during debounce, and power-loss durability remain unverified.

S4 deferred memory follow-up (`a5e9a93`): in one release run, attributed WebContent footprint was 21.3 MB before activating deferred tabs, 89.8 MB with five live views, and 14.6 MB after dropping four. These are footprint samples for live views, not total browser RAM or proof of helper termination.

M0 independent code review: fixed the S4 example Clippy blockers and added a wait to reap the save child on timeout (`49e3916`). `bash scripts/check.sh` passed with the in-progress S1–S4 changes present. The timeout branch itself was not exercised in that check; runtime evidence is tracked separately from the workspace gate.

M0 release verification: S1 WebKit reported sidebar FCP at 69.0 ms from page navigation; IPC arrived 1,522.6 ms from main entry (not compositor presentation). Chrome readiness IPC arrived at 1,462.7 ms; one run without cache purge is not formal cold-start evidence. S2 completed 60 extra switches (p95 18.236 ms) and 3 reparent round trips with zero missed reparent ACKs; the unchanged cold-baseline RSS gate failed (+559.7%). S3 cadence passed at 60.0 fps with resize and a visible end-window sample; real click/Esc remained NOT-PROVEN. S4 retained the last committed full snapshot with SQLite integrity intact in 3/3 independent release runs after verified SIGKILL with a newer snapshot queued. This does not prove power-loss durability. M0 remains open.

S5 release: resume requested byte 27,787,264, matching the partial size at cancel; Range check passed. Pause remains unsupported. S6 local TLS: positive control served the fixture; WebKit sent certificate-unknown alerts, but the body callback did not arrive. Verdict PARTIAL; error page and proceed-once remain unimplemented.

S4 review follow-up (`7bc3ef9`): the writer acknowledges the second snapshot after arming its debounce deadline. The independent release run verified SIGKILL, the last committed snapshot and SQLite integrity. Production wiring and power loss remain unverified.

M0 exit blockers: S1 formal cold-start timing and S3 real click/Esc and compositor evidence are missing; both still need macOS 14 coverage. S2 cold-baseline RSS still fails. S4 consistently meeting the end-to-end target is unproven. S5 pause and production resume handling, and S6 certificate error UI and proceed-once, are unresolved. No fallback approval or threshold change is implied by the spike results.

Review follow-up: S1 benchmark runner self-test covers silent child timeout and cleanup. Two non-purged release launches took 1935.4 ms and 487.2 ms; warm verdict FAIL (500 ms limit). No cold result. S5 release verified HTTP Range starts `[0, 26476544]`, with the resumed offset exactly matching bytes on disk at cancellation. S6 release rejected incomplete fixture arguments (exit 1); fixture mode cannot report full S6 PASS. S3 local preflight: Accessibility not trusted and `xctrace` unavailable.

S2 warm-init diagnostic (`CORA_S2_WARM=1`, release order control/warm/warm/control): all four runs completed teardown and failed the unchanged pre-WebKit RSS gate (+375.9%, +775.6%, +515.6%, +566.6%). Warm-only comparisons changed by +16.1% and −18.9% after the full workload, relative to one throwaway view dropped and sampled after a fixed settle. These single RSS samples do not establish stability, isolate helper memory, or prove or disprove a leak.

S4 release active-tab end-to-end comparison (eager/lazy/lazy/eager/eager/lazy): all 6 passed functional restore. Active tab verified at 1014/564/589 ms eager (median 589 ms) and 930/623/476 ms lazy (median 623 ms), measured from pre-spawn in both modes. Full eager restore took 1014/763/789 ms. Lazy validates metadata for five tabs but restores only the active WebView in this batch. Three runs per mode do not establish a speedup or consistent compliance with the 1000 ms target.

S5 release follow-up: direct top-level `Content-Disposition: attachment` navigation passed on Wry 0.58.2 using only public API. The isolated probe verified one GET, one start, one successful completion and exact file bytes. The existing resume probe passed the exact offset check (26738688 bytes), and all four targets had native quarantine without fixture markers. Overall S5 remains PARTIAL: public pause is unsupported and the resume probe is not production wiring.

S5 attachment rerun passed with a private destination and a two-second observation window after completion. S6 reproducible fixture: the Python positive control read the marker, and WebKit sent certificate-unknown alerts. WebKit did not deliver the body callback; the probe returned PARTIAL (exit 2). No OS trust changes, certificate error UI, or proceed-once.

S1 chrome-first experiment (`CORA_BENCH_DEFER_CONTENT=1` with `CORA_BENCH=1`): eight interleaved release runs without cache purge. Median chrome-ready IPC was 536.55 ms control and 470.25 ms deferred; median content page-finished was 466.55 ms control and 537.8 ms deferred. Both clocks start in main. Deferred content trades earlier chrome readiness for later content completion in this sample; default startup and acceptance gates are unchanged. This is not cold-start or compositor evidence.

S6 correlated rerun (`python3 scripts/s6_tls_fixture.py --webkit-probe target/release/examples/s6_find_private --probe-timeout 35`): the Python control read the marker. During the separate WebKit interval, the server recorded two `SSLV3_ALERT_CERTIFICATE_UNKNOWN` alerts. The probe exited 2 without timing out; body inspection remained unverified. This does not close S6.

S2 release follow-up: a forced early deadline reports final teardown RSS as unavailable. A complete run measured main-process physical footprint at 20579264 bytes after warm-up and 26264512 bytes after final teardown. RSS still failed the unchanged gate (+566.1%). S6 runner self-test verifies fail-open/timeout status handling separately from the Python fixture verdict; WebKit remains PARTIAL.

S1 operator-run cold benchmark (`scripts/s1_cold_start.py --cold --runs 5`): 1520.3/1556.7/1483.5/1214.3/416.3 ms from main entry to chrome-ready IPC. All five produced timing samples; only one met 1000 ms. Median 1483.5 ms, p95/max 1556.7 ms. Verdict FAIL. Cache preparation was operator-attested, not instrumented; this is not compositor evidence.

S1 second operator-run cold batch: 1218.0/1125.1/1173.6/1216.1/1128.3 ms. Median 1173.6 ms, p95/max 1218.0 ms. All five produced timings; none met 1000 ms. Verdict FAIL. The lower median does not establish a code-level improvement.

S1 operator cold phase diagnostic (`--cold --runs 2 --phases`): 1294.5/1352.3 ms (median 1323.4 ms), both over 1000 ms. Main entry to native window built: 369.9/412.6 ms; native window to sidebar WebView built: 283.4/315.7 ms; sidebar build to window/Views ready: 33.8/35.6 ms; then to chrome-ready IPC: 607.4/588.4 ms. The post-build interval is the largest measured segment, not a root-cause attribution or compositor timing.

S1 cold protocol diagnostic (`39d7140`): 1147.8/1251.0 ms, both over 1000 ms. Run 2 phase trace shows 593.9 ms from Views ready to sidebar protocol entry, then 17.7 ms to chrome-ready IPC. The protocol response was built within the same 0.1 ms timestamp resolution. Only run 2 phase detail was supplied; the delay before protocol entry is not yet attributed.

S1 operator cold A/B (`d298f91`, `--cold --ab --runs 10 --phases`): all ten runs captured both milestones; neither arm met the 1000 ms chrome-ready limit in any run. A (eager): chrome median 1256.6 ms, p95/max 1305.0 ms; content median 1152.7 ms. B (deferred): chrome median 1222.2 ms, p95/max 1314.3 ms; content median 1319.9 ms. B lowered the chrome median by 34.4 ms and raised the content median by 167.2 ms. Keep the default eager path; cold-start gate remains FAIL.

S1 standalone window-only screen (`spikes/s1-window-compare`): 10 interleaved release runs per toolkit, without purge. Main to window handle median: tao 114.86 ms, winit 127.22 ms. Window creation call median: tao 49.56 ms, winit 44.63 ms. Both create inside their event loop, at tao Init and winit resumed respectively. No overall advantage was observed for winit in this screen. Keep tao; WebView, compositor, and cold-start acceptance were not tested by this probe.

S3 Accessibility-enabled release batch: click and Esc delivery passed 4/5. One run received neither click nor Esc despite a visible key window on the active Space. Overall probe: 3 PASS, 1 PARTIAL (animation cadence), 1 FAIL (input delivery). Delivery is demonstrated but not reliable yet. Compositor FPS and macOS 14 remain unverified.

S3 guarded input follow-up: 4/5 release runs passed. In the failed run the probe posted the click with the window visible, key and on the active Space, but received no DOM click. Esc was not sent. Window readiness alone did not resolve the failure; compositor FPS and macOS 14 remain unverified.

S3 automated local-input diagnostic (`CORA_SPIKE_LOCAL_CLICK=1`): window-targeted NSEvent clicks reached the DOM in 3/5 release runs. Two calls to `NSWindow sendEvent:` produced no DOM click. Global dispatch was skipped in all five. The intermittent miss is not exclusive to global injection; this diagnostic does not establish the root cause or satisfy real click/Esc acceptance.

S3 local viewport gate: 8/10 release runs received the DOM click. In both misses the viewport gate passed and `NSWindow sendEvent:` was called, but no DOM click arrived. Matching viewport dimensions alone does not resolve the miss. Stop this diagnostic branch; real input acceptance remains open.

### 3b. Commits by task

| Task | Commit |
|---|---|
| Toolchain pin + gitignore | `6105c36` |
| Brand assets (W-07) | `4d56a7f` |
| BRD, PRD, architecture (W-09, W-10) | `853a6a3` |
| Test plans | `c0cdb23` |
| Tracker + tooling | `7107b2a` |
| Workspace + S1 skeleton (W-14) | `b337b9a` |
| Empty asset dirs | `5a2e3b8` |
| S1 protocol, logging, resize (W-16) | `f76e04d` |
| S4 session store (W-17) | `d94615b` |
| Tracker S1/S4 | `8b6c756` |
| `cora-spikes` crate | `eaf93b0` |
| S2 tabs (W-18) | `e0367ca` |
| S5 downloads (W-19) | `6944888` |
| S6 find/private (W-20) | `a44fc89` |
| Tracker S2/S5/S6 | `23ed7b9` |
| S3 IPC (W-21) | `39b7200` |
| Tracker + doc 03 S3 | `c5e8ab4` |

Figma work (W-01..W-08, W-12, W-15) lives in the Figma file, not in git.

## 4. Blockers and open decisions

| ID | Type | Item | Needed from | Impact | Status |
|---|---|---|---|---|---|
| B-01 | Blocker | Rust toolchain: rustup stable (rustc/cargo 1.100.1, rustfmt, clippy) installed 2026-12-04 | Kay approved | - | CLOSED 2026-12-04 |
| B-02 | Decision | Wry + WKWebView with HTML chrome for macOS MVP (ADR-001/002) | Kay | Engine and chrome selected; M0 gates unchanged | CLOSED |
| B-03 | Decision | Final logo | Kay | - | CLOSED (cora-crescent) |
| B-04 | Decision | AI assistant panel: DROPPED by Kay 2026-12-03 (no AI features; PRD A5, BRD OD-04) | Kay | - | CLOSED (dropped) |
| B-05 | Constraint | Figma Starter plan: max 3 pages, UI frames are Sections on page Design System | Kay (upgrade or new file) | Cosmetic | ACCEPTED |
| B-06 | Decision | Minimum macOS version (PRD A3): macOS 14+ on Apple Silicon, recommendation accepted | Kay | Build target | CLOSED 2026-12-03 |
| B-07 | Decision | REVISED 2026-12-09: sidebar Cmd+S, Save page Cmd+Shift+S. Earlier decision: palette Cmd+K, sidebar toggle Cmd+Shift+S, Cmd+T new tab, Cmd+S Save page | Kay | FR-TAB-08, FR-CMD-01, tests 04/05 | CLOSED 2026-12-03 (confirmed) |
| B-08 | Blocker | Cora Figma file must be open with Desktop Bridge plugin to continue Figma work. Blocks FR-ERR-03 frame, GAP-12 tokens, DD-09 | Kay (open Cora file, run bridge) | Design work | CLOSED 2026-12-04 (Cora file connected) |
| B-09 | Decision | License and public repository (01 OD-11, OD-12) | Kay | Blocks open-source release and FR-SET-13 | OPEN |
| B-10 | Task | Lethe rebrand (NFR-DIST-02, T-501; moved before Stage 1) | Kay | Kay approved removing the former name, its profile and its identifier on 2026-12-09; verification pending | OPEN |
| B-11 | Spike | Per-tab memory/CPU on WKWebView (03 ADR-005) | Kay | Blocks FR-TAB-15 design | OPEN |
| B-12 | Decision | Brand message and 404 behaviour (01 OD-13, OD-15); default search engine RESOLVED as Google | Kay | Copy and behaviour | OPEN |
| B-13 | Decision | Crash report destination (01 OD-17) | Kay | Blocks FR-SEC-08 | OPEN |
| B-14 | Spike | Password save and autofill inside WKWebView | Kay | Blocks FR-SEC-07 design | OPEN |
| B-15 | Spike | What certificate failure detail and network checks the app can read (03 §5.5a) | Kay | Blocks the detail rows of FR-SEC-05 and FR-ERR-04 | OPEN |
| B-16 | Decision | Privacy policy named in onboarding does not exist (01 OD-18); license also open (B-09) | Kay | Blocks release of FR-ONB-01 copy | OPEN |
| B-17 | Decision | Keep the app open after closing the last window and restore the session on Dock reopen? | Kay | FR-MENU-06 last-window behavior only | OPEN |

## 5. Design audit defects (must close before design sign-off)

| ID | Defect | Frames | Status |
|---|---|---|---|
| DD-01 | Empty favicon squares | Tab and PinnedTab components; mock screens | FIXED IN FIGMA & APP: Lucide globe fallback (`makeGlobeSvg`) |
| DD-02 | Address bar URL wraps | Shared AddressBar variants and instances | FIXED IN FIGMA & APP (`4437281`): single-line `text-overflow: ellipsis` + URL tooltip |
| DD-03 | Hero image looks broken | Main frames | FIXED IN FIGMA: editorial illustration (M4 Onboarding) |
| DD-04 | Excess blank space and unloaded-looking content | Settings, New Tab, Split view | UPDATED IN FIGMA & APP (`c28ff9b`, `4437281`): centered New Tab with Title 20/28 clock & Lucide favorite icons; Settings/Split view in M3/M4 |
| DD-05 | Active tab relies on fill alone | Shared Tab/active and instances | FIXED IN FIGMA & APP: 2 px accent indicator + `bg/active` fill |
| DD-06 | Collapsed peek looks like expanded sidebar | Main / Sidebar Collapsed + Peek | FIXED IN FIGMA & APP (`4437281`): floating `260px` `bg/elevated` card (`top: 56px`, `1px border/default`, `--shadow-popover`), left-edge hover/backdrop dismiss verified in `m2_verify` |
| DD-07 | New Tab favorite tiles have no icons | New Tab page | FIXED IN FIGMA & APP (`c28ff9b`, `4437281`): six distinct 20 px Lucide 1.5 px stroke glyphs + edit modal with `border/control` & focus rings |
| DD-08 | App icon off-center and instances not scaling | Logo, Settings / About, Onboarding | FIXED IN FIGMA: all 8 app icon instances centered and proportional; source ICO at 16/32/48 px shown on Logo board |
| DD-09 | Remove AI assistant panel (FR-ADV-02 dropped 2026-12-03): AI assistant panel frame, Summarize chip, sparkles icon | AI assistant panel frame; Summarize chip and sparkles icon wherever used | FIXED IN FIGMA 2026-12-04: AI frame, Summarize text and sparkles icon removed (update banner now uses refresh-cw)|
| DD-10 | Shortcuts in Figma contradict B-07 (05 GAP-15) | Settings / Shortcuts, Page actions, Command Palette | FIXED IN FIGMA & DOCS 2026-12-09 |
| DD-11 | Telemetry toggles contradict NFR-SEC-02 (05 GAP-16) | Onboarding / 4 Privacy, Privacy & Security | FIXED IN FIGMA & DOCS 2026-12-09 |
| DD-12 | Engine label says Chromium (05 GAP-17) | Settings / About | FIXED IN FIGMA & DOCS 2026-12-09 |
| DD-13 | Archive search missing (05 GAP-18) | Archived tabs | FIXED IN FIGMA & DOCS 2026-12-09 |
| DD-14 | Unreachable page buttons differ from FR-ERR-02 (05 GAP-19) | Error · Site can’t be reached | FIXED IN FIGMA & DOCS 2026-12-09 |
| DD-15 | Clear data dialog differs from FR-HIS-03 (05 GAP-20) | Dialog / Clear browsing data | FIXED IN FIGMA & DOCS 2026-12-09 |
| DD-16 | Default search engine differs (05 GAP-21) | Settings / Search, Onboarding / 3 | FIXED IN FIGMA & DOCS 2026-12-09 |
| DD-17 | Automatic update switch is on although the check must be opt-in (05 GAP-22) | Settings / About | OPEN |
| DD-18 | Error pages looked generic: icon circle, boxed checklist with ticks on failures (05 GAP-23) | Six Error frames | FIXED IN FIGMA & DOCS 2026-12-09 |
| DD-19 | Error codes used Chromium names (05 GAP-24) | Six Error frames | FIXED IN FIGMA & DOCS 2026-12-09 |
| DD-20 | PRD and tests described 3 onboarding steps; Figma has 4 | Onboarding | FIXED IN DOCS 2026-12-09; app rework in FR-ONB-01 |
| DD-21 | Welcome has no Skip control (05 GAP-25) | Onboarding / 1 Welcome | OPEN |
| DD-22 | Onboarding asks to accept a license and privacy policy that do not exist (05 GAP-26) | Onboarding / 4 Privacy | OPEN |

Design gap GAP-09 (content card radius): RESOLVED 2026-12-04, radius 12 (`radius/lg`) applied in Figma (recommended default; Kay may still override).

## 6. Requirement tracker (generated from PRD)

Columns: Milestone is the planned delivery; Design = Figma status; Build = implementation; Test = result of its test cases (see 04/05); Notes = blockers, PR/commit, date done.

| ID | Requirement | Pri | Milestone | Design | Build | Test | Notes |
|---|---|---|---|---|---|---|---|
| FR-NAV-01 | Enter URL or search text in address bar; Enter navigates; invalid URL falls back to def... | P0 | M1 | DRAFT | DONE | PART | `d2a9505`, `cf4292f`: `resolve_to_url` (IDN, malformed IPv6, length cap, scheme block) + `m1_verify` PASS |
| FR-NAV-02 | Back, Forward, Reload (Stop while loading) controls with correct enabled/disabled state | P0 | M1 | DRAFT | DONE | PART | `bd05472`: Back/Forward/Reload/Stop (`WKWebView::stopLoading`) + `m1_verify` PASS |
| FR-NAV-03 | Address bar shows lock icon for HTTPS, warning for HTTP/invalid cert; click opens site... | P0 | M1 | DRAFT | DONE | PART | `a50e839`: lock/warning icon in address bar + `m1_verify` PASS (Site info popover is M3 `FR-SEC-01`) |
| FR-NAV-04 | Cmd+L focuses address bar and selects all; Esc restores URL | P0 | M1 | DRAFT | DONE | PART | `cf4292f`: native menu `Cmd+L` + `FocusAddressBar` + `Esc` restores URL & returns content focus (collapsed M2 `FR-TAB-08` pending) |
| FR-NAV-05 | Inline autocomplete from history/bookmarks/open tabs | P1 | M2 | DRAFT | DONE | PART | `2025a8f`, `1f23cc0`: `palette::autocomplete_prefix` + inline URL selection & `inputType` guard (`m2_verify` PASS) |
| FR-NAV-06 | Loading indicator for the active tab; title and favicon update after load | P0 | M1 | DRAFT | DONE | PART | `bd05472`: 60fps CSS spinner, title update, favicon extraction + globe fallback (`m1_verify` PASS) |
| FR-NAV-07 | HTTPS-first: try https before http when scheme omitted; interstitial before http-only load | P1 | M3 | DRAFT | DONE | PART | `ca9b71a`: HTTPS-first upgrade attempt with HTTP warning fallback in navigation/handlers |
| FR-NAV-08 | Link hover shows destination URL in status pill | P2 | M4 | DRAFT | DONE | PART | `ca9b71a`, `b36a411`: `#hover-url-pill` via `poll_hover_url` (`m3_m4_verify` PASS) |
| FR-NAV-09 | Address bar on top of the page (optional): back, forward, reload/stop, security icon, f... | P1 | M5 | DRAFT | TODO | - | Added 2026-12-09 |
| FR-TAB-01 | Open new tab (Cmd+T), close tab (Cmd+W), reopen closed tab (Cmd+Shift+T) | P0 | M1 | DRAFT | DONE | PART | `e73ebb7`: 50-entry closed stack, index restore, `Cmd+T` focuses address bar + `m1_verify` PASS |
| FR-TAB-02 | Vertical tab list in sidebar; click to switch; active tab visually distinct (contrast AA) | P0 | M1 | DRAFT | DONE | PART | `d2a9505`: sidebar tab list + 2px `#F4F4F5` indicator + `m1_verify` PASS |
| FR-TAB-03 | Pinned tabs grid (one level) above tab list; pin/unpin from context menu or drag | P0 | M2 | DRAFT | DONE | PART | `fbff123`: 4-col pinned grid (`#pinned-grid`), Pin/Unpin context menu, single-level drag reorder + `m2_verify` PASS |
| FR-TAB-04 | Tab states: loading spinner, audio playing, muted, hover with close button, unread dot... | P1 | M2 | DRAFT | DONE | PART | `e389bf7`: loading spinner, live audio poll (`poll_audio_state`), muted badge, hover close button, pinned unread dot (`m2_verify` PASS) |
| FR-TAB-05 | Tab context menu: Pin/Unpin, Duplicate, Mute/Unmute, Copy link, Move to new window, Clo... | P1 | M2 | DRAFT | DONE | PART | `fbff123`, `e389bf7`: full 8-item context menu incl. Mute/Unmute, Move to new window (`reparent_webview`), Close others, Close below (`m2_verify` PASS) |
| FR-TAB-06 | Drag to reorder tabs; drag between pinned and normal area | P1 | M2 | DRAFT | DONE | PART | `fbff123`, `e389bf7`: `TabManager::move_tab` + HTML5 drag-and-drop reorder across pinned grid and normal tab list (`m2_verify` PASS) |
| FR-TAB-07 | Cmd+1..9 jump to tab; Cmd+Shift+[ / ] prev/next | P1 | M2 | DRAFT | DONE | PART | `e389bf7`: `menu.rs` accelerators `Cmd+1..9` & `Cmd+Shift+[ / ]` + `tabs.rs` unit tests PASS |
| FR-TAB-08 | Sidebar collapse/expand (Cmd+S or toggle button; Save page is Cmd+Shift+S); collapsed s... | P0 | M2 | DRAFT | TODO | - | Rework 2026-12-09: shortcut is now Cmd+S; Save page moves to Cmd+Shift+S. Before: `6686bdd`: `Cmd+Shift+S` + toggle btn, 48px topbar, left-edge `<=8px` hover peek overlay (`m2_verify` PASS) |
| FR-TAB-09 | Sidebar width fixed 260px (resizable 220-360 in P2); persisted | P1 | M2 | DRAFT | DONE | PART | `6686bdd`: 260px `--sidebar-width` (`DS-TOKENS-COMPUTED`), `cora-core::ui_prefs` persisted collapse state (`ui_prefs` unit tests PASS) |
| FR-TAB-10 | Session restore: reopen last tabs, pinned tabs, order, active tab after quit/crash | P0 | M3 | DRAFT | DONE | PART | `2782f30`, `ca9b71a`, `b36a411`: SQLite session persistence (500 ms debounce + close flush) & lazy discarded restore (`cora-store` + `m3_m4_verify` PASS) |
| FR-TAB-11 | Tab overview grid with search (Cmd+Shift+A) | P1 | M2 | DRAFT | DONE | PART | `c28ff9b`: `Cmd+Shift+A` + `#overview-overlay` searchable card grid, click switch & close (`m2_verify` PASS) |
| FR-TAB-12 | Tab discard of inactive tabs under memory pressure (setting) | P2 | M4 | NONE | DONE | PART | `ca9b71a`, `b36a411`: `TabManager::set_discarded`, `capture_interaction_state`/`restore_interaction_state` & `discard_tab` (`m3_m4_verify` PASS) |
| FR-CMD-01 | Cmd+K opens palette over scrim (Cmd+T = new tab); Esc closes | P0 | M2 | DRAFT | DONE | PART | `2025a8f`: `Cmd+K` / `Cmd+T` palette modal over backdrop scrim + `Esc` dismiss (`m2_verify` PASS) |
| FR-CMD-02 | Result groups: Search, Open tabs, History, Bookmarks, Commands, ranked, keyboard naviga... | P0 | M2 | DRAFT | DONE | PART | `2025a8f`: `cora-core::palette` ranked 5-group results + Up/Down/Enter/Cmd+Enter (`palette` unit + `m2_verify` PASS) |
| FR-CMD-03 | Commands: toggle sidebar, open settings, clear data, toggle private window, etc. with s... | P1 | M2 | DRAFT | DONE | PART | `2025a8f`: built-in command registry with macOS shortcut hints (`palette` unit + `m2_verify` PASS) |
| FR-CMD-04 | Enter on tab result switches to the tab instead of opening a duplicate | P1 | M2 | DRAFT | DONE | PART | `2025a8f`: `PaletteAction::ActivateTab` activates existing tab (`tabs.len()` unchanged, `m2_verify` PASS) |
| FR-FIND-01 | Cmd+F opens find bar; incremental match highlight; count "n of m"; Enter/Shift+Enter ne... | P0 | M1 | DRAFT | DONE | PART | `87554d5`, `af1addc`: `WKWebView.findString` + `n of m` + empty/0-of-0 states + `m1_verify` wrap PASS |
| FR-FIND-02 | Case-sensitive toggle | P2 | M4 | DRAFT | DONE | PART | `ca9b71a`, `b36a411`: `#find-case-btn` (`Aa`) + `WKFindConfiguration` `case_sensitive` (`m3_m4_verify` PASS) |
| FR-DL-01 | Downloads start from links; progress, pause/resume/cancel; default folder ~/Downloads | P0 | M3 | DRAFT | DONE | PART | `2782f30`, `ca9b71a`, `b36a411`: `WKDownload` start/progress/cancel/resume + SQLite persistence + `~/Downloads` (`m3_m4_verify` PASS) |
| FR-DL-02 | Downloads popover: active (progress bar), completed, failed with Retry; Show in Finder;... | P0 | M3 | DRAFT | DONE | PART | `ca9b71a`, `b36a411`: `#downloads-panel` active/completed/failed, Retry, Show in Finder, Open (`m3_m4_verify` PASS) |
| FR-DL-03 | Filename collisions get numeric suffix; no overwrite | P0 | M3 | DRAFT | DONE | PART | `a50e839`, `ca9b71a`: safe path reservation with numeric suffix (`download` unit tests PASS) |
| FR-DL-04 | Warn before opening executables; quarantine attribute set | P1 | M3 | DRAFT | DONE | PART | `ca9b71a`, `b36a411`: `blocker::is_executable_filename` + confirmation warning modal (`blocker` unit + `m3_m4_verify` PASS) |
| FR-HIS-01 | Record visited pages (title, URL, time) except private window | P0 | M3 | DRAFT | DONE | PART | `2782f30`, `ca9b71a`: SQLite `history` recording skipping `is_private` tabs (`cora-store` unit PASS) |
| FR-HIS-02 | History page: search, group by Today/Yesterday/date, remove single entry | P0 | M3 | DRAFT | DONE | PART | `ca9b71a`, `b36a411`: History panel search, date groups (`Today`/`Yesterday`/date), single delete (`m3_m4_verify` PASS) |
| FR-HIS-03 | Clear browsing data: range (last hour, 24 hours, 7 days, all time) and types (history,... | P0 | M3 | DRAFT | TODO | - | Rework 2026-12-09: 7 days default and saved passwords switch (PRD 13.2). Before: `ca9b71a`: Clear Browsing Data dialog clearing SQLite history + `WKWebsiteDataStore` cache/cookies |
| FR-HIS-04 | Cmd+Y opens history | P2 | M4 | DRAFT | DONE | PART | `ca9b71a`: `Cmd+Y` native menu item + Chrome handler opens History panel |
| FR-BKM-01 | Add bookmark (Cmd+D) popover with name and folder; Save/Cancel/Remove | P0 | M3 | DRAFT | DONE | PART | `ca9b71a`, `b36a411`: `Cmd+D` Add Bookmark popover w/ name, folder selector, Save/Cancel/Remove (`m3_m4_verify` PASS) |
| FR-BKM-02 | Bookmarks page: folder list with counts, rows, search, edit/delete | P1 | M3 | DRAFT | DONE | PART | `ca9b71a`, `b36a411`: Bookmarks panel w/ folders + counts, search, edit/delete (`m3_m4_verify` PASS) |
| FR-BKM-03 | Import bookmarks/history from Chrome/Safari/Arc during onboarding or settings | P2 | M4 | DRAFT | DONE | PART | `ca9b71a`: `web_ops::import_bookmarks` Chrome/Arc JSON + Safari plist parser in Settings & Onboarding |
| FR-SEC-01 | Site info popover: connection secure/not, certificate details, cookies count, site sett... | P0 | M3 | DRAFT | DONE | PART | `ca9b71a`, `b36a411`: Site info popover (security state, cert host, `WKHTTPCookieStore` count, site permissions/zoom/tracker toggle; `m3_m4_verify` PASS) |
| FR-SEC-02 | Per-site permissions (camera, microphone, location, notifications): ask/allow/block, pe... | P1 | M3 | DRAFT | DONE | PART | `2782f30`, `ca9b71a`: SQLite `site_permissions` per-origin Ask/Allow/Block persistence (`cora-store` tests PASS) |
| FR-SEC-03 | Permission request prompt with device selection and Allow/Block/Dismiss | P1 | M3 | DRAFT | DONE | PART | `ca9b71a`: `WKUIDelegate` media capture hook + `#perm-prompt` w/ device selector & Allow/Block/Dismiss |
| FR-SEC-04 | Tracker/ad-content blocking default on, per-site toggle | P1 | M3 | DRAFT | DONE | PART | `ca9b71a`: `blocker.rs` `WKContentRuleListStore` default-on rules + SQLite `content_block_exceptions` |
| FR-SEC-05 | Certificate error interstitial: Go back (primary), Advanced (ghost) | P0 | M1 | DRAFT | TODO | - | Rework 2026-12-09: new error layout and certificate rows (PRD 13.3); app not checked. Before: `a50e839`: `CoraNavigationDelegate` + Go back/Advanced/Proceed + `m1_verify` self-signed TLS PASS |
| FR-SEC-06 | Private window: no history/cookie persistence, distinct banner, closes wipes data | P1 | M4 | DRAFT | DONE | PART | `ca9b71a`, `b36a411`: `with_incognito(true)` non-persistent store, `#private-banner`, history exclusion (`m3_m4_verify` PASS) |
| FR-SEC-07 | Password manager with a platform-neutral interface: offer to save, autofill after confi... | P2 | M4 | DRAFT | TODO | - | Design updated 2026-12-09 (Passwords page, generic wording); not built |
| FR-SEC-08 | Optional crash reports: off by default, switch in onboarding and Privacy & Security; no... | P1 | M5 | DRAFT | TODO | - | Added 2026-12-09 |
| FR-MENU-01 | Page actions (...) menu with items and shortcuts (zoom, print, save, view source, etc.) | P1 | M3 | DRAFT | DONE | PART | `ca9b71a`: Page Actions (`...`) popover with zoom, Print, Save Page, View Source, Find, Split, PiP, Share |
| FR-MENU-02 | Share menu: Copy link, Copy as Markdown link, AirDrop, Mail, Messages, Print, QR code | P1 | M3 | DRAFT | DONE | PART | `ca9b71a`, `b36a411`: Share popover w/ Copy link, Markdown link, OS targets, Print, pure-Rust SVG QR (`qr` unit + `m3_m4_verify` PASS) |
| FR-MENU-03 | Toasts (success, info, warning, error) and update banner; auto-dismiss rules | P1 | M3 | DRAFT | DONE | PART | `ca9b71a`, `b36a411`: `#toast-stack` Info/Success/Warning/Error levels + 4s non-error auto-dismiss (`m3_m4_verify` PASS) |
| FR-MENU-04 | Page zoom (Cmd +/-/0) persisted per site | P1 | M3 | DRAFT | DONE | PART | `2782f30`, `ca9b71a`, `b36a411`: `Cmd +/-/0` + UI controls persisted in SQLite `site_zoom` (`cora-store` + `m3_m4_verify` PASS) |
| FR-MENU-05 | Native macOS menu bar with all shortcuts | P0 | M1 | NONE | DONE | PART | `bd05472`, `ca9b71a`: `muda` menu bar synced across M1-M4 commands (`menu` unit tests + `m1_verify` PASS) |
| FR-MENU-06 | Native window controls and shortcuts | P0 | M5 | DRAFT | TODO | - | T-507: code written 2026-12-09, not compiled or run. Per-state close-button inset (16, 26) open and (18, 22) collapsed, Close Window Cmd+Shift+W, full-screen state event that removes the reserved space. Cmd+M and Ctrl+Cmd+F were already in the Window menu. Button positions are derived from tao, not measured. Last-window behavior pending B-17. |
| FR-SET-01 | Settings window with nav: General, Appearance, Privacy & Security, Search, Sidebar & Ta... | P0 | M3 | DRAFT | DONE | PART | `ca9b71a`, `b36a411`: `#settings-modal` 10-section Settings view (`m3_m4_verify` `settingsNav: 10` PASS) |
| FR-SET-02 | General: default browser, startup behavior, home page, open links in, language, spellch... | P0 | M3 | DRAFT | DONE | PART | `2782f30`, `ca9b71a`: General settings UI + TOML persistence (startup, homepage, links, language, spellcheck, default browser check) |
| FR-SET-03 | Appearance: dark-only note, sidebar width/position, density; accent not selectable | P1 | M3 | DRAFT | DONE | PART | `ca9b71a`: Appearance section w/ dark-only note, sidebar width, density, fixed accent |
| FR-SET-04 | Search: default engine list (add custom), suggestions toggle; default engine is Google | P0 | M3 | DRAFT | TODO | - | Rework 2026-12-09: default engine Google (code default duckduckgo). Before: `2782f30`, `ca9b71a`: 4 seeded search engines + custom engine add + suggestions toggle |
| FR-SET-05 | Sidebar and Tabs: auto-hide, pinned behavior, tab close behavior | P1 | M3 | DRAFT | DONE | PART | `ca9b71a`: Sidebar & Tabs section (auto-hide, pinned behavior, tab close/discard controls) |
| FR-SET-06 | Shortcuts: view list of shortcuts (P1); remap (P2) | P1 | M3 | DRAFT | DONE | PART | `ca9b71a`: P1 DONE (macOS shortcuts list rendered in Settings); P2 interactive remap deferred |
| FR-SET-07 | About: logo, version, architecture (Rust, Wry, WebKit WKWebView, HTML/CSS interface), c... | P1 | M3 | DRAFT | TODO | - | Rework 2026-12-09: show architecture row. Before: `ca9b71a`: About section w/ Cora logo, version, opt-in update toggle & local `CheckForUpdates` toast flow |
| FR-SET-08 | Settings persisted in a local file; schema versioned | P0 | M3 | NONE | DONE | PART | `2782f30`: `cora_core::settings` v1 TOML atomic save + future-schema read-only guard (`settings` unit tests PASS) |
| FR-ONB-01 | First-run flow: Welcome, Import, Search engine + default browser, Privacy; skippable | P1 | M4 | DRAFT | TODO | - | Rework 2026-12-09: add the Privacy step (4 steps). Before: `ca9b71a`, `b36a411`: 3-step skippable `#onboarding-modal` (`m3_m4_verify` PASS) |
| FR-ADV-01 | Split view: two pages side by side, draggable divider, focus ring on active pane | P1 | M4 | DRAFT | DONE | PART | `ca9b71a`, `b36a411`: `SplitLayout` side-by-side WKWebViews + draggable `#split-divider` + focus ring (`m3_m4_verify` PASS) |
| FR-ADV-02 | DROPPED (Kay, 2026-12-03): no AI features. Former: AI assistant side panel (summary chip, chat, attach) | P2 | M4 | DROPPED | DROPPED | DROPPED (N/A) | B-04 closed; Figma removal DD-09 (BLOCKED B-08) |
| FR-ADV-03 | Picture-in-picture for video | P1 | M4 | DRAFT | DONE | PART | `ca9b71a`: `Views::request_pip` HTML5 video PiP request/exit wired to Page Actions & palette |
| FR-ADV-04 | New tab page: clock, greeting, search field, 6 favorite tiles (editable) | P1 | M2 | DRAFT | DONE | PART | `c28ff9b`: isolated `cora://newtab/` (`NEWTAB_CSP`, no `window.ipc`), live clock, greeting, search submit, 6 editable favorite tiles (`m2_verify` PASS) |
| FR-ERR-01 | No internet page with Retry | P0 | M1 | DRAFT | TODO | - | Rework 2026-12-09: new error layout and detail rows (PRD 13.3); app not checked. Before: `a50e839`: `-1009`/`-1005` `CoraNavigationDelegate` + Retry page (`cert_error` unit tests PASS; live Wi-Fi-off manual test pending) |
| FR-ERR-02 | 404 / unreachable host page with Retry and Go back; the unreachable page also offers Se... | P0 | M1 | DRAFT | TODO | - | Rework 2026-12-09: add Search instead (PRD 13.1). Before: `a50e839`: HTTP 404 + `-1003`/`-1001`/`-1004` + Retry/Go back (`m1_verify` 404 & `nonexistent.invalid` PASS) Also 2026-12-09: new error layout (PRD 13.3). |
| FR-ERR-03 | Crashed-tab page with Reload | P1 | M3 | DONE (Figma `Error · Tab crashed`) | TODO | - | Rework 2026-12-09: new error layout and detail rows (PRD 13.3); app not checked. Before: `ca9b71a`, `b36a411`: `webViewWebContentProcessDidTerminate:` -> `ErrorKind::Crashed` w/ Reload (`m3_m4_verify` PASS) |
| FR-TAB-13 | Time-based tab sleep: discard inactive tabs after a set time (default 30 min, can be tu... | P0 | M5 | DRAFT | TODO | - | Added 2026-12-08 |
| FR-TAB-14 | Sleep exceptions: localhost tabs stay awake by default; user-managed "Never sleep these... | P0 | M5 | DRAFT | TODO | - | Added 2026-12-08 |
| FR-TAB-15 | Task manager (Shift+Esc, proposed): memory and CPU per tab, Sleep per tab, Wake all. Fe... | P1 | M5 | DRAFT | TODO | - | Added 2026-12-08; spike B-11 |
| FR-TAB-16 | Archived tabs: tabs unused for 7 days leave the sidebar and are listed with search and... | P1 | M5 | DRAFT | TODO | - | Added 2026-12-08 |
| FR-TAB-17 | Confirm before closing multiple tabs, with "Don't ask again" | P2 | M5 | DRAFT | TODO | - | Added 2026-12-08 |
| FR-SET-09 | Performance section: sleep on/off, delay, exceptions, localhost, memory on tab hover, o... | P0 | M5 | DRAFT | TODO | - | Added 2026-12-08 |
| FR-SET-10 | Profiles: separate cookies, history, passwords and tabs; create, switch, delete with co... | P1 | M5 | DRAFT | TODO | - | Added 2026-12-08 |
| FR-SET-11 | Downloads settings: folder, ask each time, notification, list cleanup (30 days), warn o... | P1 | M5 | DRAFT | TODO | - | Added 2026-12-08 |
| FR-SET-12 | Export bookmarks (HTML) and settings; import from a backup file | P2 | M5 | DRAFT | TODO | - | Added 2026-12-08 |
| FR-SET-13 | About shows Source code, Report a bug, Contribute and supported platforms; links open o... | P1 | M5 | DRAFT | TODO | - | Added 2026-12-08 |
| FR-SET-14 | Appearance: address bar position (Sidebar, default; or Top of page) and Show full URL (... | P1 | M5 | DRAFT | TODO | - | Added 2026-12-09 |
| FR-ONB-02 | Import shows progress, success and failure states; failure offers Try again or Skip; th... | P1 | M5 | DRAFT | TODO | - | Added 2026-12-08 |
| FR-ERR-04 | Network diagnosis from the No internet page: shows checks and "Run again" | P2 | M5 | DRAFT | TODO | - | Added 2026-12-08 |

## 7. NFR tracker

| ID | Requirement | Verified how | Build | Test | Notes |
|---|---|---|---|---|---|
| NFR-PERF-01 | Cold start to interactive window <= 1.0 s on Apple Silicon (M-series), warm <= 0.5 s. | see 04/05 test plans | TODO | - | |
| NFR-PERF-02 | UI interaction (tab switch, palette open) <= 100 ms; 60 fps sidebar animation. | see 04/05 test plans | TODO | - | |
| NFR-PERF-03 | Browser shell idle RAM <= 250 MB with 1 tab (measured, excluding page content); target set after... | see 04/05 test plans | TODO | - | |
| NFR-SEC-01 | No unsafe Rust in app code without `// SAFETY:` justification; cargo audit clean at release. | see 04/05 test plans | PART | PART | `#![forbid(unsafe_code)]` outside `cora-platform-macos`; `clippy -D warnings` clean (`cargo audit` pending) |
| NFR-SEC-02 | No usage telemetry; crash reports and update check opt-in. | see 04/05 test plans | PART | PART | Zero telemetry; opt-in `updates.check_enabled` defaults false |
| NFR-A11Y-01 | Full keyboard operation; VoiceOver labels on all icon-only controls; contrast WCAG 2.2 AA (text 4... | see 04/05 test plans | PART | PART | Tokens, `prefers-contrast: more`, `prefers-reduced-motion`, ARIA labels in code (`4437281`, `ca9b71a`); manual VoiceOver walkthrough pending |
| NFR-UX-01 | Dark only; all colors from `Cora` variables; SF Pro Rounded only; Lucide icons 1.5 stroke. | see 04/05 test plans | DONE | PART | `ds_tokens_and_css_conform` + `m2_verify` `DS-TOKENS-COMPUTED` PASS |
| NFR-REL-01 | Session restore after force-quit; no data loss of bookmarks/history on crash (atomic writes). | see 04/05 test plans | DONE | PART | SQLite WAL + atomic TOML (`settings`) + `cora-store` tests + `s4_kill` 20/20 + `m3_m4_verify` PASS |
| NFR-PLAT-01 | macOS (Apple Silicon); universal binary P2. | see 04/05 test plans | PART | PART | Verified on macOS dev host (`26.7.1`); macOS 14+ hardware matrix pending |
| NFR-DIST-01 | Signed and notarized .app/.dmg for release. | see 04/05 test plans | PART | PART | `scripts/package_release.sh` builds ad-hoc signed `Cora.app` + `Cora.icns` + `http/https` schemes (`CORA_BUILD_DMG=1` for ad-hoc DMG); Developer ID `codesign` + `notarytool` require Apple credentials |
| NFR-PERF-04 | Memory with 40 tabs measured; target set after baseline. | see 04 test plan | TODO | - | |
| NFR-DIST-02 | Lethe rebrand | TC-NFR-DIST-02-01..02; TC-UI-LETHE-BRAND-01 | PART | PART | T-501/B-10: profile `Lethe/`, database `lethe.db`, bundle ID `app.lethebrowser.Lethe`; all former-name support removed 2026-12-09. Not compiled or tested after this change; re-run `scripts/check.sh` and the verify programs. Dock/About comparison pending.
| NFR-OSS-01 | License, README, contributing guide; no secrets or personal data. | see 04 test plan | TODO | - | Review commit email and local paths in docs |

## 8. Test execution summary

| Date | Build | Suite | Run | Pass | Fail | Blocked | Notes |
|---|---|---|---|---|---|---|---|
| 2026-12-05 | `af1addc` | `scripts/check.sh` (fmt + clippy + unit) | 28 | 28 | 0 | 0 | `cora-core` 8, `cora-platform-macos` 15, `cora-store` 5 |
| 2026-12-05 | `af1addc` | `m1_verify` (live WKWebView E2E, 3 runs) | 17 | 17 | 0 | 0 | 3/3 runs PASS (1.16–1.50 s): NAV, TAB, FIND wrap/zero, 404, unreachable, self-signed TLS block+proceed |
| 2026-12-05 | `d4c1bf8` | `scripts/check.sh` + `m1_verify` + `m1_ui_verify` | 53 | 53 | 0 | 0 | 28/28 unit + 17/17 `m1_verify` + 8/8 `m1_ui_verify` (Chrome UI DOM, address submit, new tab, 404 Retry & Go back click, Find UI DOM) |
| 2026-12-05 | `a50e839` | `cora-app` autoexit smoke (`4000 ms`) | 1 | 1 | 0 | 0 | Exit 0; `cora://chrome` CSP + `content` `ipc=undefined` + resize OK |
| 2026-12-05 | `fbff123` | `scripts/check.sh` + `m2_verify` + `m1_ui_verify` + `m1_verify` + `cora-app` smoke | 65 | 65 | 0 | 0 | 33/33 unit (`ds_tokens_and_css_conform` + `tabs`/`ipc` pin tests) + 6/6 `m2_verify` + 8/8 `m1_ui_verify` + 17/17 `m1_verify` + 1/1 `cora-app` (`2500 ms`) |
| 2026-12-05 | `1f23cc0` | `scripts/check.sh` + `m2_verify` + `m1_ui_verify` + `m1_verify` + `cora-app` smoke | 75 | 75 | 0 | 0 | 38/38 unit (`palette`/`ui_prefs`/`tabs`/`ipc`/`ds_tokens`) + 11/11 `m2_verify` (all M2 FRs & DS tokens) + 8/8 `m1_ui_verify` + 17/17 `m1_verify` + 1/1 `cora-app` (`2500 ms`); 0 DOM XSS sinks in `chrome/` |
| 2026-12-05 | `4437281` | `scripts/check.sh` + `m2_verify` + `m1_ui_verify` + `m1_verify` + `cora-app` smoke | 75 | 75 | 0 | 0 | 38/38 unit (`ds_tokens_and_css_conform` w/ `--shadow-popover`, `prefers-contrast`, `prefers-reduced-motion`, `cert_error` token tests) + 11/11 `m2_verify` (incl. `peekShadow`) + 8/8 `m1_ui_verify` + 17/17 `m1_verify` + 1/1 `cora-app` (`2500 ms`) |
| 2026-12-06 | `b36a411` | `scripts/check.sh` + `m3_m4_verify` + `m2_verify` + `m1_ui_verify` + `m1_verify` + `cora-app` smoke + `package_release.sh` (unsigned dry-run) | 89 | 89 | 0 | 0 | 45/45 unit (`cora-core` 21, `cora-platform-macos` 17, `cora-store` 7) + 6/6 `m3_m4_verify` + 11/11 `m2_verify` + 8/8 `m1_ui_verify` + 17/17 `m1_verify` + 1/1 `cora-app` (`2500 ms`) + 1/1 unsigned `Cora.app` bundle; 0 DOM XSS sinks in `chrome/` |
| 2026-12-06 | HEAD (audit fixes) | `scripts/check.sh` + `m3_m4_verify` + `m2_verify` + `m1_ui_verify` + `m1_verify` + `cora-app` smoke + `package_release.sh` (ad-hoc + `Cora.icns`) | 89 | 89 | 0 | 0 | Post-build `Cora.app` audit: `target=_blank` handler, native `NSPasteboard` clipboard & AirDrop share, live History/Bookmarks search fix, Bookmark Edit, Split View Pane 2 focus/navigation + ratio controls, Private Duplicate/Home URL/auto-hide/density fixes, `Cora.icns` + `CFBundleURLTypes` + ad-hoc `codesign`; 89/89 PASS, 0 XSS sinks |

| 2026-12-09 | `aaed9e4` | `scripts/check.sh` + `m1_verify` + `m1_ui_verify` + `m2_verify` + `m3_m4_verify` | 87 | 87 | 0 | 0 | macOS 26.7.1: 45 workspace tests + 17 + 8 + 11 + 6 WKWebView checks. No manual QA, app packaging, signing, macOS 14, or M5 acceptance tests in this run. |

| 2026-12-09 | T-501 working tree | `scripts/check.sh` + `m1_verify` + `m1_ui_verify` + `m2_verify` + `m3_m4_verify` | 90 | 90 | 0 | 0 | 48 workspace tests + 42 WKWebView checks; four synthetic favorites scenarios, package structure and strict ad-hoc signature checked separately. |

## 9. Defect log

| ID | Date | Severity S1-S4 | FR/NFR | Summary | Status | Fix ref |
|---|---|---|---|---|---|---|
| DEF-01 | 2026-12-05 | S2 | FR-ERR-02, FR-SEC-05 | Go back from error page was disabled/no-op after 1 committed page because `loadHTMLString` keeps `currentItem` without pushing to `backList` | FIXED | `d4c1bf8` |

## 10. Change log

| Date | Change |
|---|---|
| 2026-12-03 | Tracker created from PRD v0.1; pre-build workstreams W-01..W-11 recorded |
| 2026-12-03 | Kay decisions applied: B-06/OD-03 macOS 14+ confirmed; B-07 shortcuts confirmed; B-04/OD-04/A5 FR-ADV-02 DROPPED (no AI); M0 spikes fixed to 6 (S1-S6); W-13 git init; B-08 Figma bridge blocker; DD-09 added |
| 2026-12-08 | Kay decisions: version 1.0.0; first users are developers (many tabs, light); macOS first, Windows/Linux later; open source. Product name Lethe. 12 FRs and 2 NFRs added (M5) |
| 2026-12-09 | Kay decisions: sidebar Cmd+S; usage data removed, crash reports stay opt-in; About shows Rust architecture; default search Google; optional top address bar; platform-neutral password manager. Added FR-NAV-09, FR-SET-14, FR-SEC-08 |
| 2026-12-09 | Kay asked for error pages without the icon and fill/border style. New shared layout (PRD 13.3); FR-ERR-01, -03, FR-SEC-05, FR-ONB-01 reopened; 4 test cases added; 07-TASK-PLAN.md created |

## 11. Session log

Append one line per working session: date, what moved, what is next.

- 2026-12-03: Figma design system + 33 screens done (draft), docs 01-06 written. Next: Kay approves Rust install (B-01), then M0 spikes.
- 2026-12-03 (later): all docs 01-06 written and cross-checked: 240 functional TCs, 129 UI TCs, 75/75 PRD IDs traced. Shortcut conflicts in PRD resolved (B-07). Next: Kay reviews docs, decides B-01..B-07.
- 2026-12-03 (decisions): Kay confirmed shortcuts (B-07), macOS 14+ (B-06), dropped AI (B-04). Git init done (W-13). Next: Kay opens Cora Figma file for B-08 (FR-ERR-03 frame, GAP-12 tokens, DD-09, GAP-09 radius); B-01 Rust install still pending.
- 2026-12-03 (later): logo replaced by `cora-crescent` (single logo family in Figma), font changed to SF Pro Rounded. Open: favicon fallback, 16px logo check, contrast fixes (tertiary text).
- 2026-12-04: Rust 1.100.1 installed, workspace skeleton added and passing `scripts/check.sh`; B-01 closed. Next: spike S1 (tao window + wry WebView), then S2-S6. Figma tasks blocked by B-08.
- 2026-12-04 (later): B-08 closed. Figma: crash page, DD-09, GAP-12 tokens, GAP-09 radius 12 applied. Next: S1 result, then S2-S6.
- 2026-12-04 (S1): window + 2 child WebViews run without panic; render unverified (no screen capture permission). Next: grant Screen Recording to terminal, re-capture, test resize, release build + first-paint measure, then S2-S6.
- 2026-12-04 (S1/S4): S1 log evidence and S4 kill test 20/20. Next: grant Screen Recording (render proof), S2, S3, S5, S6.
- 2026-12-04 (S2, S5, S6): S2 latency/state/reparent ok but RSS leak criterion fails (needs soak); S5 partial (no pause, wry crash on resumed downloads); S6 find + private pass, cert flow not built. S3 still TODO (first subagent returned only a plan; rerun dispatched). Screen Recording still not granted: S1 render unproven. Spike crate `cora-spikes` added.
- 2026-12-04 (S3): IPC, CSP and overlay hit tests verified. M0 stays open: verify real click/Esc, compositor behavior and macOS 14; resolve the remaining spike gaps or accept fallbacks.
- 2026-12-05: Isolated `content` WebView from `window.ipc` and `cora://`, wired `download.rs` and `cert_error.rs`, fixed `s5_attach.rs` clippy gate. Closed M0 with ADR resolutions in `03-TECH-ARCHITECTURE.md` §9.1 (macOS 14 test deferred to CI/M4; dev runs natively on macOS 26.7.1). Next: M1 core browsing (IPC contract, multi-tab, address bar navigation).
- 2026-12-05 (M1 slice 1 & 2): Added `cora-core` IPC + `TabManager` + URL/search sanitizer, interactive `chrome/` dark sidebar (`d2a9505`), native macOS menu bar (`muda` in `menu.rs`, FR-MENU-05), and Find in Page (`WKWebView.findString` + `n of m` count in `find.rs`, FR-FIND-01); 23 workspace unit tests pass. Next: error pages (`FR-ERR-01/02`, `FR-SEC-05` `WKNavigationDelegate`), Stop button/lock icon (`FR-NAV-02/03`), and formal M1 P0 manual/automated test execution (`04/05`).
- 2026-12-05 (M1 complete): Completed all 12 M1 FRs across itemized commits (`cf4292f` FR-NAV-01/04, `e73ebb7` FR-TAB-01, `87554d5` FR-FIND-01 UI, `bd05472` FR-NAV-02/06 & FR-MENU-05, `a50e839` FR-NAV-03, FR-ERR-01/02 & FR-SEC-05, `af1addc` `m1_verify` E2E). `scripts/check.sh` (28/28 unit) and `m1_verify` (17/17 x 3 runs) pass. Next: Kay manual/visual UI sign-off on M1, then start M2 Sidebar + palette (`FR-TAB-03/08`, `FR-CMD-01..04`, `FR-ADV-04`).
- 2026-12-05 (M1 UI/DOM QA): Added `m1_ui_verify` testing live Chrome DOM, IPC round-trips, Find UI DOM, and `cora://err/retry` + `cora://err/back` clicks; caught and fixed `DEF-01` (Go back from error page when `loadHTMLString` keeps `currentItem`, `d4c1bf8`). Next: Kay visual check of `cora-app`, then M2.
- 2026-12-05 (M2 Design System + FR-TAB-03): Applied Figma `Cora` tokens (`chrome/tokens.css`, `tokens.json`, zero hex/rgb literals in `style.css`), `cora-crescent` sidebar SVG, macOS DarkAqua window + `#141416` backdrop + 8 px inset / 12 px radius `CALayer` content card (`0a93ae1`), and implemented `FR-TAB-03` 4-column pinned grid, right-click Pin/Unpin/Duplicate/Copy/Close context menu, and single-level drag reorder (`fbff123`). Verified with 33/33 unit + 6/6 `m2_verify` + 8/8 `m1_ui_verify` + 17/17 `m1_verify` + `cora-app` smoke. Next: `FR-TAB-08` (sidebar collapse/peek) and `FR-CMD-01/02` (command palette).
- 2026-12-05 (M2 complete): Implemented remaining all 14 M2 FRs across itemized commits — `e389bf7` (`FR-TAB-04..07` audio/mute/unread, 8-item context menu, move-to-new-window reparenting, drag reorder, `Cmd+1..9` & `Cmd+Shift+[/]`), `6686bdd` (`FR-TAB-08,09` sidebar collapse topbar, hover peek, persisted `ui_prefs`), `2025a8f` (`FR-CMD-01..04, FR-NAV-05` command palette + inline URL autocomplete), `c28ff9b` (`FR-TAB-11, FR-ADV-04` `Cmd+Shift+A` tab overview + isolated `cora://newtab/`), and `1f23cc0` (autocomplete `inputType` fix, `m1_verify` `MainEventsCleared` timer fix, expanded 11-check `m2_verify`). Verified clean HEAD with 38/38 unit + 11/11 `m2_verify` + 8/8 `m1_ui_verify` + 17/17 `m1_verify` + `cora-app` smoke (`2500 ms`) + 0 DOM XSS sinks. Next: Kay manual/visual walkthrough of M1+M2, then M3 Data + privacy.
- 2026-12-05 (Design audit fixes `4437281`): Closed M1/M2 app-side design audit defects — added `--shadow-popover` (`DS-15`) across floating overlays & peek sidebar (`DD-06`, `top: 56px`), `--color-border-control` (`#6C6C70`) & focus rings on `newtab.css`/`cert_error.rs`, replaced hardcoded hex palette in `cert_error.rs` with embedded `tokens.css` + Lucide `1.5px` error icons, added `@media (prefers-contrast: more)` (`GAP-12`, `TC-A11Y-CONTRAST-01`) and `@media (prefers-reduced-motion: reduce)` (`TC-A11Y-MOTION-01`), matched `newtab` clock to Title 20/28 & icons to 16/20 px (`DS-08`, `DS-11`), added `#address-input` ellipsis + tooltip (`DD-02`), danger count tint on find 0-of-0, and VoiceOver labels (`§5.1`). Re-verified 75/75 checks PASS (`38` unit + `11` `m2_verify` + `8` `m1_ui_verify` + `17` `m1_verify` + `cora-app` smoke). Next: Kay visual sign-off on M1+M2, then M3 Data + privacy.
- 2026-12-06 (M3 + M4 implementation & verification `2782f30`, `ca9b71a`, `b36a411`): Implemented all 28 M3 FRs and 9/10 active M4 FRs — persistent SQLite v2 store (history, bookmarks/folders, downloads, site permissions/zoom, search engines, content-blocker exceptions), atomic v1 TOML settings (`cora_core::settings`), HTTPS-first upgrade, session restore w/ lazy discarded tabs, executable download warning + quarantine, History/Bookmarks/Add-Bookmark/Downloads/Clear-Data/Site-Info/Page-Actions/Share (+ pure-Rust SVG QR)/Permission-Prompt/View-Source/Toasts/Settings (10 sections)/Onboarding panels (`chrome/panels.js`), tracker blocking (`WKContentRuleListStore`), private windows (`with_incognito`), side-by-side split view, HTML5 video PiP, link hover URL pill, case-sensitive find, and tab-crash recovery (`ErrorKind::Crashed`). Added `m3_m4_verify` E2E suite & `scripts/package_release.sh`. Verified clean HEAD `b36a411`: 89/89 checks PASS (`45` unit + `6` `m3_m4_verify` + `11` `m2_verify` + `8` `m1_ui_verify` + `17` `m1_verify` + `cora-app` smoke + unsigned `Cora.app` bundle + 0 XSS sinks). Remaining: P2 `FR-SEC-07` Keychain form autofill, Developer ID signing/notarization (`NFR-DIST-01`), and Kay manual/VoiceOver/hardware QA.
- 2026-12-06 (Live `Cora.app` audit & UX fixes): Audited full function, UI, and UX flows against `Cora.app`. Fixed `target=_blank` / `window.open` handling (`with_new_window_req_handler` + `open_links_in`), History/Bookmarks search losing input/focus on keystroke, Bookmark Manager row Edit action, native `NSPasteboard` clipboard & `NSSharingService` AirDrop share + percent-encoded Mail/Messages URIs, Split View Pane 2 targeting + exit cleanup on tab close + ratio/close buttons in `#split-bar`, Private Window leak on `TabDuplicate`, Settings `auto_hide`/`density`/real `NSWorkspace` default-browser detection, `StartupBehavior::Home` URL resolution, and `Cora.icns` + `http`/`https` `CFBundleURLTypes` + ad-hoc `codesign` in `scripts/package_release.sh`. Re-verified 89/89 PASS and launched `Cora.app`.
- 2026-12-08: docs 01–06 updated for Lethe 1.0.0; no code was read or run. Next: confirm new priorities, close DD-10..16 in Figma, spike B-11, choose license (B-09).
- 2026-12-09: Figma updated (DD-10..16 fixed) and docs updated; no code changed. Next: rework 5 FRs, build M5, decide OD-13, OD-15, OD-17, resolve DD-17.
- 2026-12-09 (later): error pages redrawn in Figma; all docs updated; task plan added; no code read or changed. Next: follow 07-TASK-PLAN.md stage 0.
- 2026-12-09 (implementation baseline): `aaed9e4` passed the 87 automated checks in §8. Recorded NFR-DIST-02 and FR-MENU-06. Live Figma confirmed DD-17 and DD-21 still open. No product code changed. Next: Kay approval before T-501; identifier/data migration and last-window behavior remain separate decisions.
- 2026-12-09 (T-501): renamed the app and code to Lethe. Temporary app-data copy preserved tabs, active pin, history, bookmarks and settings; a loopback login persisted with the same synthetic WebKit bundle ID. Original fixture reopened in Cora. No real profile, real bundle ID or Keychain test. Main window shows the new wordmark and symbol (not in Figma 17:12247); 16 px favicon ripples are hard to distinguish, 32 px partly distinguishable. The generated 1024 px ICNS has an 823 × 822 px opaque body; live Dock comparison is pending. Settings → About loads the 96 px icon in `m3_m4_verify`; the full layout and native About panel were not visually compared. New Tab favorites are copied from `cora://newtab` to `lethe://newtab` only if absent. Four synthetic bundle tests passed: copy with old value unchanged, retain existing Lethe value, reject malformed legacy payload, and leave empty profiles unchanged. T-507 not started.
- 2026-12-09 (T-501 follow-up): Kay approved removing all support for the former name. Removed the legacy profile fallback, `cora.db`, `cora://`, the `CORA_*` variables, the New Tab favorites copy (`newtab_favorites`) and the old bundle identifier; new identifier is `app.lethebrowser.Lethe`. Code, scripts and chrome contain no former-name references except `collection` in `chrome/tokens.json`, which must match the Figma collection. Not compiled or tested here (no Rust toolchain in the sandbox); Kay must run `scripts/check.sh` and the verify programs. Data under the old identifier is not carried over.
- 2026-12-09 (Figma check): compared live Figma `Main / Sidebar Open` (17:12247) with `chrome/style.css` and `tokens.css` by measured values, not by app screenshot. Differences recorded as GAP-27..29 in 05; no CSS changed because the Figma values conflict with the token scales, GAP-12 and DS-04. Next: Kay decides GAP-27..29.
- 2026-12-09 (cleanup): Kay approved deleting the retired crescent brand folder and its zip; both removed along with the `.gitignore` entry. Brand assets live in `assets/brand/` and `Lethe-brand-assets/`.
- 2026-12-09 (T-507): window controls were already native (transparent title bar, hidden title, full-size content view). Added per-sidebar-state traffic-light inset, `Close Window` (Cmd+Shift+W) that shares the close-request path, and a `window_fullscreen` chrome event that removes the reserved space in full screen. Not compiled or run here. Open: measure button position on the Mac, run TC-FR-MENU-06-01..03 and TC-UI-NATIVE-WINDOW-01..02. B-17 untouched.
- 2026-12-09 (live check): built `Lethe.app` (debug) opened on the Mac. Sidebar-open window shows native buttons, close button measured about x 15.5 and center y 24.5 (target 16, 26; JPEG capture, about 1 px error). Collapsed, peek, full screen and Close Window not yet checked. Defect found and fixed: the address-bar security icon lost its `security-btn` class in `app.js` and rendered as a white box (introduced with the M3/M4 site info work). Needs a rebuild to confirm.
