# Lethe Browser — UI/UX Test Plan

> **Naming:** the product is **Lethe**: `lethe-*` crates, `lethe://`, `Lethe.app` and `LETHE_*`. The profile lives in `Lethe/` (database `lethe.db`); support for profiles, schemes and variables of the former name was removed on 2026-12-09. The bundle identifier is `app.lethebrowser.Lethe`. The Figma variable collection keeps its original name.

Version: 1.0.0 | Date: 2026-12-09 | Owner: Kay | Status: Draft for review
Related: 02-PRD.md (source of truth), 04-TEST-PLAN-FUNCTIONAL.md, 06-PROGRESS-TRACKER.md
Design source of truth: Figma file `o58WEkUowypEyP3zud1UU5`, page `lethe`, sections `UI · Core`, `UI · Panels`, `UI · Advanced`, `UI · Settings`, `UI · v1.0.0 Tambahan`, variable collection `Cora` (32 variables).

Scope of this document: visual fidelity against Figma, design-system conformance, interaction and UX behavior, accessibility (NFR-A11Y-01), and a usability test script. Functional behavior (what a feature does) is covered in 04-TEST-PLAN-FUNCTIONAL.md; this plan only references FR IDs for traceability.

---

## 1. Scope and approach

### 1.1 Design-to-build fidelity

| Item | Rule |
|---|---|
| Reference frames | 33 Figma frames (listed in §3). Frame size 1512x982 unless noted. |
| Reference states | Each frame is the design reference for its default state. Hover, active, focus, disabled, loading, error and empty states are checked against the component states in the same section of Figma; where a state has no Figma frame, it is a **design gap** (§7) and the test is blocked until designed. |
| Token source | Only the `Cora` variable collection. Build reads tokens from a generated `tokens.json` exported from Figma; hand-typed hex values are a defect (DS-03). |
| Fidelity target | Build screenshots match Figma within the tolerances in §1.3. Anything outside tolerance is a defect unless logged as an approved deviation with a Figma update. |

### 1.2 Tooling

| Step | Tool | Output |
|---|---|---|
| Export Figma reference | Figma REST API `GET /v1/images/o58WEkUowypEyP3zud1UU5?ids=<frame-node-ids>&scale=1` and `scale=2` (personal access token stored in local env, never committed) | `ref/1x/<frame>.png`, `ref/2x/<frame>.png` |
| Capture app window | `screencapture -x -o -l <windowid> <file>.png` (`-x` silent, `-o` no shadow). Window ID from Quartz: `python3 -c "import Quartz;..."` using `CGWindowListCopyWindowInfo`, filter by owner name `Lethe` | `app/1x/<case>.png`, `app/2x/<case>.png` (2x via Retina display or `--scale 2` setting on a Retina host) |
| Normalize | Crop to frame bounds; scale app capture to Figma frame size if DPR differs; strip dynamic regions (clock on New Tab, download progress, cursor) via a mask file per frame | `norm/` |
| Pixel diff | Python 3 + Pillow + NumPy: per-pixel ΔE (CIE76 is sufficient for this check) and SSIM (scikit-image). Pass if §1.3 thresholds hold | `diff/<case>.json`, `diff/<case>-heat.png` |
| Manual review | Side-by-side overlay at 2x for anything that fails auto-diff; reviewer signs off in the result log (§8) | Log entry |

Rule: the pixel-diff script is a test artifact; it lives with the test code and runs in CI on `ui-snapshot` jobs once M2 ships.

### 1.3 Tolerances

| Tolerance ID | Applies to | Threshold |
|---|---|---|
| TOL-COLOR | Fills, borders, text colors | Exact hex for token-bound fills. ΔE (CIE76) ≤ 2.0 for anti-aliased text edges. |
| TOL-POS | Element position and size | ±1 px at 1x, ±2 px at 2x. |
| TOL-TYPE | Font family, size, weight, line height | Family, size and weight exact. Line height ±1 px. |
| TOL-PIXEL | Whole-frame diff after masking | ≤ 0.5 % of pixels with ΔE > 2.0; SSIM ≥ 0.98. |
| TOL-ANIM | Timing of transitions | 150–250 ms target; measured duration within ±30 ms of spec. |
| TOL-FPS | Animation frame rate | ≥ 58 fps average, no frame > 33 ms during sidebar collapse/peek. |

### 1.4 Out of scope for this plan

- Native macOS menu bar rendering (verified in FR-MENU-05 functional tests).
- Web page content rendering (owned by WKWebView; only chrome around it is tested).
- Light theme, accent colors, Windows/Linux (non-goals per PRD §2).
- Zoom/Dynamic Type scaling (see §5.6).

---

## 2. Design-system conformance checklist

Each DS item is checked once per build candidate (M2 onward) by an automated token audit plus a manual spot check.

| ID | Check | Expected | Method | Priority |
|---|---|---|---|---|
| DS-01 | Color tokens present | All 13 color variables in `Cora` used by the build: bg/base `#0E0E10`, bg/sidebar `#141416`, bg/surface `#1A1A1D`, bg/elevated `#222226`, text/primary `#F4F4F5`, text/secondary `#A1A1AA`, text/tertiary `#96969F`, accent `#F4F4F5`, border/subtle `#242428`, border/default `#34343A`, danger `#FF6B6B`, success `#5BD98A`, warning `#F2B84B` | Token audit: compare `tokens.json` to Figma export; grep build for each hex | P0 |
| DS-02 | Token-to-code mapping | Every color in code references a named token (e.g. `color.bg.base`), not a literal | Lint rule on `ui/` sources (CSS custom properties or Rust constants) | P0 |
| DS-03 | No hard-coded colors | Zero hex/rgb/hsl literals outside `tokens.*`; zero `rgba()` tints not derived from a token | Grep CI gate: `#[0-9A-Fa-f]{3,8}` and `rgb(` outside token file = fail | P0 |
| DS-04 | Spacing scale | Only 2, 4, 8, 12, 16, 24, 32 px for padding, margin, gap | Token audit; computed-style sweep on Main, Settings, Downloads | P0 |
| DS-05 | Radius scale | Only 4, 6, 8, 12, 16, full (999 px) | Token audit + computed-style sweep | P0 |
| DS-06 | Content card | Content card uses radius 12 (`radius/lg`), resolved in GAP-09 (Figma updated 2026-12-04). Card inset 8 px from window edges and sidebar | Measure card bounds against Figma at 1x | P0 |
| DS-07 | Sidebar width | 260 px at default; 260 px ± 0 at 720x480 through 2560x1440 | `DOM.getBoundingClientRect` / AX frame | P0 |
| DS-08 | Type styles | Only the 7 text styles: Lethe/Display 28/34 Semibold (error page titles), Title 20/28 Semibold, Heading 15/20 Semibold, Body 13/18 Regular, Body Medium 13/18 Medium, Caption 11/14 Medium, URL 13/18 Regular | Computed-style sweep: font-size, weight, line-height tuples must match one of the seven | P0 |
| DS-09 | SF Pro Rounded only | `font-family` resolves to SF Pro Rounded (`ui-rounded` generic, fallback `system-ui`). No web fonts bundled for UI. Monospace only in code blocks in Settings/About if any | Computed-style sweep; font-file manifest check in build | P0 |
| DS-10 | Dark only | No `prefers-color-scheme: light` branch; the app ignores system light mode for chrome. Window appearance forced `NSAppearance.darkAqua` | Set macOS to Light, launch, screenshot Main and Settings: must match dark reference | P0 |
| DS-11 | Icon set and stroke | Lucide icons only; stroke width 1.5 px at 16 px and 20 px sizes; no filled variants except active state explicitly designed | SVG audit: `stroke-width="1.5"`; no icons from other sets in bundle | P0 |
| DS-12 | Sidebar and card geometry | Sidebar 260 px; content card radius 12 px per PRD §8 (see DS-06), inset 8 px | Pixel measurement against Figma 1x | P0 |
| DS-13 | Accent use | Accent `#F4F4F5` is used only for primary button fill, focus ring, active indicator; no other accent colors | Token usage report | P1 |
| DS-14 | Semantic colors | danger/success/warning used only for their semantic meaning (errors, success toasts, warnings) | Code review checklist; visual check on Toasts and Downloads | P1 |
| DS-15 | Shadows and elevation | Elevation expressed by bg/elevated and border/subtle; no drop shadows beyond the single popover shadow defined in Figma (if any); token must exist | Token audit | P1 |
| DS-16 | Logo asset | App uses the Lethe ripple logo assets from `Lethe-brand-assets/` (symbol, wordmark, app icon, favicon); no active UI uses `cora-crescent` | Asset check against exported Lethe files | P2 (blocked until assets are exported, tracker B-10) |

---

## 3. Screen-by-screen visual test cases

Conventions:
- ID format `TC-UI-<SCREEN>-<nn>`. Screen slugs in §3 headings.
- "Figma frame" is the exact frame name in Figma.
- States: D = default, H = hover, A = active/pressed, F = focus (keyboard), Dis = disabled, L = loading, E = error, Em = empty. Cases marked `n/a` for a state mean the state does not exist on that surface.
- Every case checks TOL-POS, TOL-COLOR and TOL-TYPE unless stated otherwise. Unless a row says otherwise, "Expected" means "matches Figma frame".
- Figma frame names match PRD frame column. One mismatch is logged as GAP-05.

### 3.1 Main window

#### Native window chrome and brand

| Test ID | Req | State | Expected | Method |
|---|---|---|---|---|
| TC-UI-NATIVE-WINDOW-01 | FR-MENU-06 | Sidebar open, collapsed and peek; active and inactive | Standard controls at PRD §13.4 positions; OS hover, Option-click and inactive visuals; no fake or overlapping clickable controls | Inspect native bounds and record measured sizes on each tested macOS version; check system AX labels and hit-test clearance |
| TC-UI-NATIVE-WINDOW-02 | FR-MENU-06 | Enter/exit full screen, resize, move to a second display; normal, new, private and Settings windows | No stale reserved gap in full screen; clearance and drag area return on exit; no clipping or overlap across sizes/displays | Native full-screen walkthrough and screenshots; mark unavailable macOS 14 or second-display cases not run. In full screen the web chrome draws the buttons (PRD §13.4): check their size and pitch against the native ones, the disabled Minimize and the exit glyph |
| TC-UI-LETHE-BRAND-01 | NFR-DIST-02 | Dock, About and internal pages | Lethe assets per PRD §13.5, with Dock icon sized on the macOS grid and favicon legible at 16 and 32 px | Compare Dock screenshot with grid; inspect source asset, rendered favicon and About |

#### MAIN-SIDEBAR-OPEN (Figma frame: `Main / Sidebar Open`)

| TC ID | PRD FR ID | Figma frame | Check | Expected | Tolerance |
|---|---|---|---|---|---|
| TC-UI-MAIN-SIDEBAR-OPEN-01 | FR-NAV-02 | Main / Sidebar Open | Back, Forward, Reload toolbar state (D/Dis) | Back disabled at first page and Forward disabled with no forward history use text/tertiary; enabled use text/secondary; Reload shows as Stop while loading | TOL-COLOR, TOL-POS |
| TC-UI-MAIN-SIDEBAR-OPEN-02 | FR-NAV-03 | Main / Sidebar Open (address bar in the header) | Address bar security icon (HTTPS / HTTP / invalid cert) | HTTPS shows lock; HTTP and invalid cert show warning in warning token; icon Lucide 1.5 px stroke | TOL-COLOR, TOL-POS |
| TC-UI-MAIN-SIDEBAR-OPEN-03 | FR-NAV-01 | Main / Sidebar Open (address bar in the header) | Address bar focus (F) | 2 px focus ring in accent with 2 px offset; no layout shift | TOL-POS ±1 px |
| TC-UI-MAIN-SIDEBAR-OPEN-04 | FR-TAB-02 | Main / Sidebar Open | Active tab row (A) vs inactive row (D) | Active row shows bg/elevated fill and an accent indicator bar (2 px); title in text/primary. Inactive row title in text/secondary. Contrast ≥ 3:1 between active and inactive row boundary (see §5.2) | TOL-COLOR |
| TC-UI-MAIN-SIDEBAR-OPEN-05 | FR-TAB-03 | Main / Sidebar Open | Pinned tab grid above tab list | Grid of 54 x 40 tiles (radius 10, fill bg/surface) with favicon, 8 px gap, 4 columns, 1 px divider below the grid (GAP-29); no empty squares (GAP-01 must be closed) | TOL-POS, visual |
| TC-UI-MAIN-SIDEBAR-OPEN-06 | FR-TAB-04 | Main / Sidebar Open | Tab row loading (L), audio (playing), muted, hover with close button (H) | Loading spinner 11 px in text/secondary; audio icon; muted icon; close button appears only on hover/focus | TOL-POS ±1 px |
| TC-UI-MAIN-SIDEBAR-OPEN-07 | FR-TAB-09 | Main / Sidebar Open | Sidebar width | Exactly 260 px; content card inset 8 px; card radius per DS-06 | TOL-POS ±1 px |
| TC-UI-MAIN-SIDEBAR-OPEN-08 | FR-NAV-06 | Main / Sidebar Open | Tab title and favicon after load | Title replaces URL in row; favicon updates; no flash of empty tile | Visual |
| TC-UI-MAIN-SIDEBAR-OPEN-09 | FR-NAV-08 | Adjust / U-08 | Link address label | Bottom right of the page, 8 pt in; bg/elevated, 11 pt text/secondary, cut in the middle; moves left from under the pointer | TOL-POS, visual |
| TC-UI-MAIN-SIDEBAR-OPEN-10 | FR-TAB-06 | Main / Sidebar Open | Drag preview (A) | Dragged tile/row shows elevated preview; drop indicator is a 2 px accent line | TOL-COLOR |
| TC-UI-MAIN-SIDEBAR-OPEN-11 | FR-NAV-01 | Main / Sidebar Open (address bar in the header) | Address bar with long URL (D) | URL in URL style 13/18; host visible, path truncated end; no wrapping onto a second line (GAP-02) | TOL-TYPE |
| TC-UI-MAIN-SIDEBAR-OPEN-12 | FR-TAB-01 | Main / Sidebar Open | New tab control (D, H) | "New tab" row at the end of the tab list (16 px plus icon and the text "New tab", text/tertiary, 34 px high, hover fill bg/hover) as in Figma 17:12297; tooltip with the shortcut. Replaces the former icon-only button in the brand row (changed 2026-12-09 on Kay's request) | TOL-COLOR |
| TC-UI-MAIN-SIDEBAR-OPEN-13 | FR-TAB-01 | Main / Sidebar Open | Empty tab list (Em) | Tab list area shows Caption text in text/tertiary only if contrast passes (see §5.2; currently fails, use text/secondary) | TOL-COLOR |
| TC-UI-MAIN-SIDEBAR-OPEN-14 | FR-BKM-04 | Main / Address Bar on Top | Bookmarks section under the pinned tabs (D, H, F, A) | Header in Caption text/secondary with a chevron; rows 28 px, 12 px indent per level, folder or site icon and title; at most 40% of the window; one divider above the tab list | TOL-POS, TOL-COLOR |

#### MAIN-SIDEBAR-COLLAPSED-PEEK (Figma frame: `Main / Sidebar Collapsed + Peek`)

| TC ID | PRD FR ID | Figma frame | Check | Expected | Tolerance |
|---|---|---|---|---|---|
| TC-UI-MAIN-SIDEBAR-COLLAPSED-PEEK-01 | FR-TAB-08 | Main / Sidebar Collapsed + Peek | Collapsed state (D) | The content card fills the window with an 8 px inset; its first row is the 48 px toolbar: sidebar toggle, Back, Forward, Reload, address, bookmark, downloads, share, more; no window buttons | TOL-POS ±1 px |
| TC-UI-MAIN-SIDEBAR-COLLAPSED-PEEK-02 | FR-TAB-08 | Main / Sidebar Collapsed + Peek | Peek state (hover left edge) | Sidebar appears as an overlay with shadow/elevation distinct from docked state; content does not reflow; peek layer ≥ 1 px outline in border/default | TOL-COLOR, visual |
| TC-UI-MAIN-SIDEBAR-COLLAPSED-PEEK-03 | FR-TAB-08 | Main / Sidebar Collapsed + Peek | Peek vs expanded distinction (GAP-06) | Peek must differ from expanded sidebar: narrower affordances, no docked background seam, dismiss on mouse leave. Floating panel verified in Figma; verify pointer-leave behavior in running app | Visual, manual review |
| TC-UI-MAIN-SIDEBAR-COLLAPSED-PEEK-04 | FR-TAB-08 | Main / Sidebar Collapsed + Peek | Sidebar toggle focus (F) | Toggle shows focus ring; Cmd+S (revised by Kay 2026-12-09) | TOL-POS ±1 px |

### 3.2 Overlays

#### OVERLAY-COMMAND-PALETTE (Figma frame: `Overlay / Command Palette`)

| TC ID | PRD FR ID | Figma frame | Check | Expected | Tolerance |
|---|---|---|---|---|---|
| TC-UI-OVERLAY-COMMAND-PALETTE-01 | FR-CMD-01 | Overlay / Command Palette | Scrim over content (D) | Scrim covers content area only; scrim color uses a token (no literal black with alpha, DS-03); palette centred horizontally, top offset per Figma | TOL-POS ±2 px, TOL-COLOR |
| TC-UI-OVERLAY-COMMAND-PALETTE-02 | FR-CMD-02 | Overlay / Command Palette | Result groups (Search, Open tabs, History, Bookmarks, Commands) | Group headers in Caption 11/14 text/tertiary (fails contrast, see §5.2: use text/secondary); group order matches PRD; max rows per group per Figma | TOL-TYPE, TOL-COLOR |
| TC-UI-OVERLAY-COMMAND-PALETTE-03 | FR-CMD-02 | Overlay / Command Palette | Highlighted row (A via keyboard) | Row fill bg/elevated; text/primary; right-aligned shortcut hint in text/secondary | TOL-COLOR |
| TC-UI-OVERLAY-COMMAND-PALETTE-04 | FR-CMD-03 | Overlay / Command Palette | Command rows show shortcut hints | Hint text right aligned, URL style or Caption; key glyphs (⌘, ⇧) match macOS glyphs | TOL-TYPE |
| TC-UI-OVERLAY-COMMAND-PALETTE-05 | FR-NAV-05 | Overlay / Command Palette | Inline autocomplete (P1) | Completed suffix shown in text/tertiary and selected-text style; Tab or End accepts | TOL-COLOR (see §5.2) |
| TC-UI-OVERLAY-COMMAND-PALETTE-06 | FR-CMD-02 | Overlay / Command Palette | Empty result (Em) | Single line "No results" in Body 13/18 text/secondary; no blank panel | Visual |
| TC-UI-OVERLAY-COMMAND-PALETTE-07 | FR-CMD-02 | Overlay / Command Palette | Long title in results (D) | Title truncates with ellipsis at one line; full title in tooltip | TOL-POS |

#### OVERLAY-FIND-IN-PAGE (Figma frame: `Overlay / Find in Page`)

| TC ID | PRD FR ID | Figma frame | Check | Expected | Tolerance |
|---|---|---|---|---|---|
| TC-UI-OVERLAY-FIND-IN-PAGE-01 | FR-FIND-01 | Overlay / Find in Page | Find bar (D) | Field, "n of m" count in Caption 11/14, prev/next and close icon buttons 1.5 px stroke | TOL-POS ±1 px, TOL-TYPE |
| TC-UI-OVERLAY-FIND-IN-PAGE-02 | FR-FIND-01 | Overlay / Find in Page | No matches (E) | Field border switches to danger; count reads "0 of 0"; text in danger only if contrast passes (6.26:1 on surface) | TOL-COLOR |
| TC-UI-OVERLAY-FIND-IN-PAGE-03 | FR-FIND-02 | Overlay / Find in Page | Case-sensitive toggle (P2) | Toggle on: accent fill; off: outline; focus ring visible | TOL-COLOR |
| TC-UI-OVERLAY-FIND-IN-PAGE-04 | FR-FIND-01 | Overlay / Find in Page | Empty query (Em) | Count hidden; prev/next disabled (text/tertiary fails, use Dis token with equal reduced contrast marked as exempt for disabled, §5.2) | TOL-COLOR |

### 3.3 Sidebar states

#### SIDEBAR-TAB-CONTEXT-MENU-STATES (Figma frame: `Sidebar / Tab Context Menu + States`)

| TC ID | PRD FR ID | Figma frame | Check | Expected | Tolerance |
|---|---|---|---|---|---|
| TC-UI-SIDEBAR-TAB-CONTEXT-MENU-STATES-01 | FR-TAB-05 | Sidebar / Tab Context Menu + States | Menu items: Pin/Unpin, Duplicate, Mute/Unmute, Copy link, Move to new window, Close, Close others, Close below | Eight items in order (pinned tab: seven, ending in Close and unpin); separators per Figma; Close in danger only if Figma says so (otherwise text/primary) | Visual |
| TC-UI-SIDEBAR-TAB-CONTEXT-MENU-STATES-02 | FR-TAB-05 | Sidebar / Tab Context Menu + States | Item hover (H) and keyboard highlight (F) | Fill bg/elevated; focus ring on keyboard highlight | TOL-COLOR |
| TC-UI-SIDEBAR-TAB-CONTEXT-MENU-STATES-03 | FR-TAB-05 | Sidebar / Tab Context Menu + States | Disabled item (Dis), e.g. Close below on last tab | Text tertiary is not sufficient (3.05:1 on elevated); use disabled token per §5.2 with exemption note | TOL-COLOR |
| TC-UI-SIDEBAR-TAB-CONTEXT-MENU-STATES-04 | FR-TAB-02 | Sidebar / Tab Context Menu + States | Tab row states: D, H, A, F, Loading, Muted, Pinned unread dot | Each state matches its Figma variant; active indicator ≥ 3:1 (§5.2) | TOL-COLOR, TOL-POS |
| TC-UI-SIDEBAR-TAB-CONTEXT-MENU-STATES-05 | FR-TAB-04 | Sidebar / Tab Context Menu + States | Unread dot on pinned tile (P1) | 6 px dot, success or accent per Figma; visible at 3:1 against tile | TOL-COLOR, TOL-POS |
| TC-UI-SIDEBAR-TAB-CONTEXT-MENU-STATES-06 | FR-NAV-06 | Sidebar / Tab Context Menu + States | Loading tab (L) | Spinner replaces favicon; spinner 1.5 px stroke; spin at 60 fps (TOL-FPS) | TOL-FPS |
| TC-UI-SIDEBAR-TAB-CONTEXT-MENU-STATES-07 | FR-TAB-03 | Sidebar / Tab Context Menu + States | Pinned tile with no favicon (E) | Fallback is a Lucide globe glyph in text/secondary on bg/elevated; never an empty square (GAP-01) | Visual |
| TC-UI-SIDEBAR-TAB-CONTEXT-MENU-STATES-08 | FR-TAB-13 | Sidebar / Tab Context Menu + States | Sleeping tab and pinned tile (components Tab/asleep, PinnedTab/asleep) | Icon at 50% opacity, title in text/secondary; no new glyph | TOL-COLOR |

### 3.4 Panels and utilities

#### DOWNLOADS (Figma frame: `Downloads`)

| TC ID | PRD FR ID | Figma frame | Check | Expected | Tolerance |
|---|---|---|---|---|---|
| TC-UI-DOWNLOADS-01 | FR-DL-02 | Downloads | Active download row (L) | Progress bar 2 px, accent fill on bg/elevated track; pause/cancel icon buttons 1.5 px stroke | TOL-POS ±1 px, TOL-COLOR |
| TC-UI-DOWNLOADS-02 | FR-DL-02 | Downloads | Completed row (D) with Show in Finder | Show in Finder as text button, Caption/Body Medium; no progress bar | TOL-TYPE |
| TC-UI-DOWNLOADS-03 | FR-DL-02 | Downloads | Failed row (E) with Retry | Error label in danger; Retry button shows focus ring on keyboard focus | TOL-COLOR |
| TC-UI-DOWNLOADS-04 | FR-DL-02 | Downloads | Empty state (Em) | Message "No downloads" in Body 13/18 text/secondary; icon 20 px Lucide download in text/secondary; Clear hidden | Visual |
| TC-UI-DOWNLOADS-05 | FR-DL-03 | Downloads | Long filename (D) | Filename truncates in middle keeping extension visible; tooltip has full name | TOL-POS |
| TC-UI-DOWNLOADS-06 | FR-DL-01 | Downloads | Paused and private rows | Paused row offers Resume and Cancel; a private download is marked Private; unknown size shows a moving bar | Visual |

#### HISTORY (Figma frame: `History`)

| TC ID | PRD FR ID | Figma frame | Check | Expected | Tolerance |
|---|---|---|---|---|---|
| TC-UI-HISTORY-01 | FR-HIS-02 | History | Group headers Today / Yesterday / date | Headings in Heading 15/20 Semibold or Caption per Figma; ordering as PRD | TOL-TYPE |
| TC-UI-HISTORY-02 | FR-HIS-02 | History | Row hover (H) and selection | Checkbox, open in new tab and remove appear; a bar counts the chosen rows with Cancel and Remove; buttons have accessible labels | TOL-POS |
| TC-UI-HISTORY-03 | FR-HIS-02 | History | Search field (F) | Focus ring visible; placeholder in text/tertiary fails contrast (§5.2); use text/secondary | TOL-COLOR |
| TC-UI-HISTORY-04 | FR-HIS-02 | History | Empty result (Em) | "No matching history" message; no broken table layout | Visual |
| TC-UI-HISTORY-05 | FR-HIS-01 | History | URL column (D) | URL style 13/18 Regular, truncated with ellipsis, title in Body Medium | TOL-TYPE |

#### BOOKMARKS (Figma frame: `Bookmarks`)

| TC ID | PRD FR ID | Figma frame | Check | Expected | Tolerance |
|---|---|---|---|---|---|
| TC-UI-BOOKMARKS-01 | FR-BKM-02 | Bookmarks | Folder list with counts (D, A) | Active folder row bg/elevated with indicator; count in Caption text/secondary | TOL-COLOR |
| TC-UI-BOOKMARKS-02 | FR-BKM-02 | Bookmarks | Bookmark row hover and edit/delete (H, F) | Edit and delete icon buttons visible on hover and focus; delete uses danger on hover | TOL-COLOR |
| TC-UI-BOOKMARKS-03 | FR-BKM-02 | Bookmarks | Empty folder (Em) | Empty-state copy and icon; no blank list | Visual |
| TC-UI-BOOKMARKS-04 | FR-BKM-02 | Bookmarks | Search with no result (E) | Message in Body text/secondary; no danger color (not an error) | TOL-COLOR |

#### ADD-BOOKMARK (Figma frame: `Add bookmark`)

| TC ID | PRD FR ID | Figma frame | Check | Expected | Tolerance |
|---|---|---|---|---|---|
| TC-UI-ADD-BOOKMARK-01 | FR-BKM-01 | Add bookmark | Popover layout (D) | Name field, folder select, buttons Save (primary accent), Cancel (ghost), Remove (danger text, only when editing) | TOL-POS ±1 px |
| TC-UI-ADD-BOOKMARK-02 | FR-BKM-01 | Add bookmark | Focus order and focus ring (F) | Name field autofocused on open; ring visible on each control | TOL-COLOR |
| TC-UI-ADD-BOOKMARK-03 | FR-BKM-01 | Add bookmark | Save disabled while name empty (Dis) | Save uses disabled token; contrast exemption per §5.2 | TOL-COLOR |
| TC-UI-ADD-BOOKMARK-04 | FR-BKM-01 | Add bookmark | Long name (D) | Field scrolls, no overflow beyond popover | TOL-POS |

#### SITE-INFO (Figma frame: `Site info`)

| TC ID | PRD FR ID | Figma frame | Check | Expected | Tolerance |
|---|---|---|---|---|---|
| TC-UI-SITE-INFO-01 | FR-SEC-01 | Site info | Secure connection row (D) | Lock icon in success; label "Connection is secure"; four certificate rows (label left, value right), "Show fingerprint" button | TOL-COLOR |
| TC-UI-SITE-INFO-02 | FR-SEC-01 | Site info | Not secure row (E) | Warning icon in warning; label in text/primary | TOL-COLOR |
| TC-UI-SITE-INFO-03 | FR-SEC-02 | Site info | Site settings link (H, F) | Link focus ring; opens Permissions list | TOL-COLOR |
| TC-UI-SITE-INFO-04 | FR-SEC-02 | Site info | Permission row states ask/allow/block | Segmented or select control per Figma; selected state in accent | TOL-COLOR |

#### SHARE-MENU (Figma frame: `Share menu`)

| TC ID | PRD FR ID | Figma frame | Check | Expected | Tolerance |
|---|---|---|---|---|---|
| TC-UI-SHARE-MENU-01 | FR-MENU-02 | Share menu | Items in order: Copy link, Copy as Markdown link, AirDrop, Mail, Messages, Print, QR code | Seven items, icons 1.5 px stroke, shortcut hints where defined | TOL-POS, TOL-TYPE |
| TC-UI-SHARE-MENU-02 | FR-MENU-02 | Share menu | QR code preview (D) | QR image on bg/surface, quiet zone present, module colors are literal black/white for scannability (documented exception to DS-03) | Visual |
| TC-UI-SHARE-MENU-03 | FR-MENU-02 | Share menu | Keyboard highlight (F) | Focus ring and fill bg/elevated | TOL-COLOR |

#### PAGE-ACTIONS (Figma frame: `Page actions`)

| TC ID | PRD FR ID | Figma frame | Check | Expected | Tolerance |
|---|---|---|---|---|---|
| TC-UI-PAGE-ACTIONS-01 | FR-MENU-01 | Page actions | Items with shortcuts (D) | Zoom, print, save, view source, etc.; shortcut right aligned | TOL-TYPE |
| TC-UI-PAGE-ACTIONS-02 | FR-MENU-04 | Page actions | Zoom control (D, A) | Zoom percentage in Body Medium, +/− icon buttons 1.5 px stroke, reset on 100 % shows disabled reset | TOL-POS, TOL-COLOR |
| TC-UI-PAGE-ACTIONS-03 | FR-MENU-01 | Page actions | Disabled item (Dis), e.g. View source on internal page | Disabled token; contrast exemption per §5.2 | TOL-COLOR |

#### PERMISSION-PROMPT (Figma frame: `Permission prompt`)

| TC ID | PRD FR ID | Figma frame | Check | Expected | Tolerance |
|---|---|---|---|---|---|
| TC-UI-PERMISSION-PROMPT-01 | FR-SEC-03 | Permission prompt | Title (D) | Names the site and what it wants; an embedded site also names the page it sits in; no device list | TOL-TYPE, TOL-COLOR |
| TC-UI-PERMISSION-PROMPT-02 | FR-SEC-03 | Permission prompt | Allow / Block / Dismiss (H, F) | Allow = primary accent; Block = ghost; Dismiss = text button; focus ring visible; default focus on Block (safe default) | TOL-COLOR |
| TC-UI-PERMISSION-PROMPT-03 | FR-SEC-03 | Permission prompt | Note and closing | One note says the choice is remembered and where to change it; closing the dialog counts as Dismiss | Visual |

#### TOASTS (Figma frame: `Toasts`)

| TC ID | PRD FR ID | Figma frame | Check | Expected | Tolerance |
|---|---|---|---|---|---|
| TC-UI-TOASTS-01 | FR-MENU-03 | Toasts | Four variants: success, info, warning, error | Icon in success, text/secondary, warning, danger; border/default; 360 wide, 16 from the right and 44 from the bottom, above the page with the sidebar open or hidden | TOL-COLOR, TOL-POS |
| TC-UI-TOASTS-02 | FR-MENU-03 | Toasts | Update banner (P1) | Card above the sidebar tools: refresh icon, release name, "View release", dismiss icon. Sidebar hidden: 40 pt strip under the toolbar, same parts in one row | TOL-POS |
| TC-UI-TOASTS-03 | FR-MENU-03 | Toasts | Auto-dismiss timing | Success/info auto-dismiss after 5 s; warning/error persist until dismissed; hover pauses timer | Functional with visual check |
| TC-UI-TOASTS-04 | FR-MENU-03 | Toasts | Stacked toasts (3 at once) | Stack gap 8 px; newest nearest the corner; max 3 visible; one that leaves by itself goes before a waiting error | TOL-POS ±1 px |

### 3.5 Settings window

Common checks for all Settings frames (applied to every case below):

- Nav width and item states (D, H, A, F) match Settings nav in `UI · Settings`.
- Content column has a max width per Figma; on short content there is no large dead space (GAP-04).
- Dark only, no light-mode fallback (DS-10).

#### SETTINGS-GENERAL (Figma frame: `Settings / General`)

| TC ID | PRD FR ID | Figma frame | Check | Expected | Tolerance |
|---|---|---|---|---|---|
| TC-UI-SETTINGS-GENERAL-01 | FR-SET-02 | Settings / General | Row layout (D): default browser, startup behavior, home page, open links in, spellcheck | Label left, control right, row separators border/subtle; 8 px row padding multiples | TOL-POS ±1 px, TOL-COLOR |
| TC-UI-SETTINGS-GENERAL-02 | FR-SET-02 | Settings / General | Set-as-default button (D, F) | Primary button; focus ring visible | TOL-COLOR |
| TC-UI-SETTINGS-GENERAL-03 | FR-TAB-10 | Settings / General | Startup behavior control (restore last session) | Radio or select; explanatory Caption in text/secondary | TOL-TYPE |

#### SETTINGS-APPEARANCE (Figma frame: `Settings / Appearance`)

| TC ID | PRD FR ID | Figma frame | Check | Expected | Tolerance |
|---|---|---|---|---|---|
| TC-UI-SETTINGS-APPEARANCE-01 | FR-SET-03 | Settings / Appearance | Dark-only note | Note in Caption text/secondary; no theme switcher present; accent not selectable (no swatches) | Visual |
| TC-UI-SETTINGS-APPEARANCE-02 | FR-TAB-09 | Settings / Appearance | Sidebar width display | Shows 260 px; read-only in MVP (resizable only P2) | TOL-TYPE |
| TC-UI-SETTINGS-APPEARANCE-03 | FR-SET-03 | Settings / Appearance | Density control (D, A) | Segmented control; selected segment bg/elevated with text/primary | TOL-COLOR |
| TC-UI-SETTINGS-APPEARANCE-04 | FR-SET-03 | Settings / Appearance | Sidebar position control (left/right) | Preview thumbnail uses tokens only; selected state in accent outline | TOL-COLOR |

#### SETTINGS-PRIVACY-SECURITY (Figma frame: `Settings / Privacy & Security`)

| TC ID | PRD FR ID | Figma frame | Check | Expected | Tolerance |
|---|---|---|---|---|---|
| TC-UI-SETTINGS-PRIVACY-SECURITY-01 | FR-SEC-04 | Settings / Privacy & Security | Tracker blocking toggle (on, off) | Toggle on: accent track; off: border/default track; knob contrast ≥ 3:1 against track | TOL-COLOR, TOL-POS |
| TC-UI-SETTINGS-PRIVACY-SECURITY-02 | FR-HIS-03 | Settings / Privacy & Security | Clear browsing data: range segmented (hour/day/week/all) and types | Segments and checkboxes per Figma; destructive Clear button in danger with confirmation | TOL-COLOR |
| TC-UI-SETTINGS-PRIVACY-SECURITY-03 | FR-SEC-07 | Settings / Privacy & Security | Passwords rows | "Stored securely on this device" and "Open password manager"; no product-specific store named | Visual |
| TC-UI-SETTINGS-PRIVACY-SECURITY-04 | FR-SEC-04 | Settings / Privacy & Security | Empty per-site exceptions list (Em) | Empty message, no empty table | Visual |

#### SETTINGS-SEARCH (Figma frame: `Settings / Search`)

| TC ID | PRD FR ID | Figma frame | Check | Expected | Tolerance |
|---|---|---|---|---|---|
| TC-UI-SETTINGS-SEARCH-01 | FR-SET-04 | Settings / Search | Default engine list with radio (D, A) | Selected engine accent radio; names Body Medium; URL style for template | TOL-COLOR, TOL-TYPE |
| TC-UI-SETTINGS-SEARCH-02 | FR-SET-04 | Settings / Search | Add custom engine form (F, E) | Validation error in danger below field; Save disabled until valid | TOL-COLOR |

#### SETTINGS-SIDEBAR-TABS (Figma frame: `Settings / Sidebar & Tabs`)

| TC ID | PRD FR ID | Figma frame | Check | Expected | Tolerance |
|---|---|---|---|---|---|
| TC-UI-SETTINGS-SIDEBAR-TABS-01 | FR-SET-05 | Settings / Sidebar & Tabs | Auto-hide option set (D) | Segmented control with Never and On hover (no Always); selected in accent | TOL-COLOR |
| TC-UI-SETTINGS-SIDEBAR-TABS-02 | FR-SET-05 | Settings / Sidebar & Tabs | Pinned tabs switch and tab close choice | Labels and helper Captions readable (text/secondary) | TOL-TYPE |

#### SETTINGS-SHORTCUTS (Figma frame: `Settings / Shortcuts`)

| TC ID | PRD FR ID | Figma frame | Check | Expected | Tolerance |
|---|---|---|---|---|---|
| TC-UI-SETTINGS-SHORTCUTS-01 | FR-SET-06 | Settings / Shortcuts | Shortcut list (D) | Two columns: action (Body), key combo (URL style or Caption); glyphs ⌘ ⇧ ⌥ render in SF | TOL-TYPE |
| TC-UI-SETTINGS-SHORTCUTS-02 | FR-TAB-07 | Settings / Shortcuts | Cmd+1..9 and Cmd+Shift+[ / ] rows present | Rows exist and match PRD; no duplicate combos (GAP-10 closed 2026-12-03) | Visual |
| TC-UI-SETTINGS-SHORTCUTS-03 | FR-SET-06 | Settings / Shortcuts | Remap control (P2) | Hidden or disabled with "Soon" label in MVP | Visual |

#### SETTINGS-ABOUT (Figma frame: `Settings / About`)

| TC ID | PRD FR ID | Figma frame | Check | Expected | Tolerance |
|---|---|---|---|---|---|
| TC-UI-SETTINGS-ABOUT-01 | FR-SET-07 | Settings / About | Logo and version (D) | Lethe icon from `Lethe-brand-assets/` after NFR-DIST-02; version in URL style or Body; Open source card ends with "Privacy policy" and "Open source licenses", each with a Read button | TOL-POS, visual |
| TC-UI-SETTINGS-ABOUT-02 | FR-SET-07 | Settings / About | Check for update button (D, L, E) | Loading spinner; error text in danger ("Could not reach update server"); network call only on click (NFR-SEC-02) | TOL-COLOR |
| TC-UI-SETTINGS-ABOUT-03 | FR-SET-07 | Settings / About | Short-content layout | No large dead space below content (GAP-04) | Visual |

### 3.6 Onboarding

#### ONBOARDING-1-WELCOME (Figma frame: `Onboarding / 1 Welcome`)

| TC ID | PRD FR ID | Figma frame | Check | Expected | Tolerance |
|---|---|---|---|---|---|
| TC-UI-ONBOARDING-1-WELCOME-01 | FR-ONB-01 | Onboarding / 1 Welcome | Title, subtitle and primary action (D) | "Welcome to Lethe"; "An open-source browser that stays light, even with many tabs."; primary Get started; a Skip control (ghost, before Get started; Figma since 2026-12-10, GAP-25) | TOL-TYPE, TOL-COLOR |
| TC-UI-ONBOARDING-1-WELCOME-02 | FR-ONB-01 | Onboarding / 1 Welcome | Hero image region | Hero is real artwork, not placeholder (GAP-03) | Visual, manual |
| TC-UI-ONBOARDING-1-WELCOME-03 | FR-ONB-01 | Onboarding / 1 Welcome | Skip is reachable by keyboard (F) | Focus order: Skip, Get started; focus ring visible | TOL-COLOR |

#### ONBOARDING-2-IMPORT (Figma frame: `Onboarding / 2 Import`)

| TC ID | PRD FR ID | Figma frame | Check | Expected | Tolerance |
|---|---|---|---|---|---|
| TC-UI-ONBOARDING-2-IMPORT-01 | FR-BKM-03 | Onboarding / 2 Import | Source list: Chrome, Safari, Arc (D, A, Dis) | One choice list; below it the checkbox "Also import history (last 90 days)", unticked | TOL-COLOR |
| TC-UI-ONBOARDING-2-IMPORT-02 | FR-ONB-01 | Onboarding / 2 Import | Importing state (L) | Progress indicator and copy; Continue disabled while importing | TOL-COLOR |
| TC-UI-ONBOARDING-2-IMPORT-03 | FR-ONB-01 | Onboarding / 2 Import | Import error (E) | Error in danger with Retry and Skip | TOL-COLOR |

#### ONBOARDING-3-SEARCH-DEFAULT (Figma frame: `Onboarding / 3 Search & Default`)

| TC ID | PRD FR ID | Figma frame | Check | Expected | Tolerance |
|---|---|---|---|---|---|
| TC-UI-ONBOARDING-3-SEARCH-DEFAULT-01 | FR-ONB-01 | Onboarding / 3 Search & Default | Search engine selection (D, A) | Radio list; default first option selected | TOL-COLOR |
| TC-UI-ONBOARDING-3-SEARCH-DEFAULT-02 | FR-ONB-01 | Onboarding / 3 Search & Default | Set as default browser (D, F, E) | Primary button; if macOS call fails, error in danger and flow continues | TOL-COLOR |
| TC-UI-ONBOARDING-3-SEARCH-DEFAULT-03 | FR-ONB-01 | Onboarding / 3 Search & Default | Continue, Back and step dots | Step indicator 3 of 4; Continue primary, Back ghost | TOL-POS |

### 3.7 Advanced

#### SPLIT-VIEW (Figma frame: `Split view`)

| TC ID | PRD FR ID | Figma frame | Check | Expected | Tolerance |
|---|---|---|---|---|---|
| TC-UI-SPLIT-VIEW-01 | FR-ADV-01 | Split view | Two panes at default ratio (D) | One toolbar for the focused pane; no pane title bars; panes equal width with an 8 px gap | TOL-POS ±1 px |
| TC-UI-SPLIT-VIEW-02 | FR-ADV-01 | Split view | Focus outline on active pane (F) | 1 px accent outline on the focused pane only | TOL-COLOR |
| TC-UI-SPLIT-VIEW-03 | FR-ADV-01 | Split view | Divider hover and drag (H, A) | Resize cursor over the 8 pt gap; 1 pt accent line while hovering or dragging | Visual |
| TC-UI-SPLIT-VIEW-04 | FR-ADV-01 | Split view | Minimum pane width (900 pt window) | Panes never narrower than 320 pt; in a 900 pt window split does not open and a message says why | Visual |

#### N/A (dropped) AI-ASSISTANT-PANEL (Figma frame `AI assistant panel`: remove, DD-09)

| TC ID | PRD FR ID | Figma frame | Check | Expected | Tolerance |
|---|---|---|---|---|---|
| TC-UI-AI-ASSISTANT-PANEL-01 | FR-ADV-02 | AI assistant panel | N/A (dropped): summary chip (D, H) | Chip in bg/elevated with text/secondary; hover accent text (no longer built) | N/A |
| TC-UI-AI-ASSISTANT-PANEL-02 | FR-ADV-02 | AI assistant panel | N/A (dropped): chat input and attach (D, F, Dis) | Attach icon 1.5 px stroke; send disabled when empty (no longer built) | N/A |
| TC-UI-AI-ASSISTANT-PANEL-03 | FR-ADV-02 | AI assistant panel | N/A (dropped): not configured (Em) | DROPPED 2026-12-03: do not build UI; remove frame (DD-09) | N/A |

#### PICTURE-IN-PICTURE (Figma frame: `Picture in picture`)

| TC ID | PRD FR ID | Figma frame | Check | Expected | Tolerance |
|---|---|---|---|---|---|
| TC-UI-PICTURE-IN-PICTURE-01 | FR-ADV-03 | Picture in picture | Floating window controls on hover (H) | Play/pause, close, return buttons 1.5 px stroke on scrim-free overlay; controls hidden when idle | TOL-POS, TOL-COLOR |
| TC-UI-PICTURE-IN-PICTURE-02 | FR-ADV-03 | Picture in picture | Default corner and size | Bottom-right, 16 px margin from window edge; size per Figma | TOL-POS ±1 px |
| TC-UI-PICTURE-IN-PICTURE-03 | FR-ADV-03 | Picture in picture | Focus on close | Focus ring; VoiceOver label "Close picture in picture" | TOL-COLOR |

#### TAB-OVERVIEW (Figma frame: `Tab overview`)

| TC ID | PRD FR ID | Figma frame | Check | Expected | Tolerance |
|---|---|---|---|---|---|
| TC-UI-TAB-OVERVIEW-01 | FR-TAB-11 | Tab overview | Grid of tab cards (D) | Card radius 12; inset 8; title Caption/Body Medium truncated | TOL-POS ±1 px, TOL-TYPE |
| TC-UI-TAB-OVERVIEW-02 | FR-TAB-11 | Tab overview | Search field (F) and filtered result (A) | Matched text highlighted with accent underline, not background color that breaks contrast | TOL-COLOR |
| TC-UI-TAB-OVERVIEW-03 | FR-TAB-11 | Tab overview | No match (Em) | Message in text/secondary | Visual |

#### NEW-TAB-PAGE (Figma frame: `New Tab page`)

| TC ID | PRD FR ID | Figma frame | Check | Expected | Tolerance |
|---|---|---|---|---|---|
| TC-UI-NEW-TAB-PAGE-01 | FR-ADV-04 | New Tab page | Clock and greeting (D) | Clock Title 20/28 Semibold or Heading per Figma; dynamic; masked in diff | TOL-TYPE |
| TC-UI-NEW-TAB-PAGE-02 | FR-ADV-04 | New Tab page | Six favorite tiles (D, H, F) | Six tiles; each has an icon or favicon (GAP-07 must be closed); hover fill bg/elevated; focus ring | TOL-COLOR, visual |
| TC-UI-NEW-TAB-PAGE-03 | FR-ADV-04 | New Tab page | Empty favorites (Em) | Add-favorite tile shown with Lucide plus icon and label "Add favorite" | Visual |
| TC-UI-NEW-TAB-PAGE-04 | FR-ADV-04 | New Tab page | Search field (F) | Focus ring; placeholder contrast per §5.2 | TOL-COLOR |

### 3.8 Private window and errors

#### PRIVATE-WINDOW (Figma frame: `Private window`)

| TC ID | PRD FR ID | Figma frame | Check | Expected | Tolerance |
|---|---|---|---|---|---|
| TC-UI-PRIVATE-WINDOW-01 | FR-SEC-06 | Private window | Distinct banner (D) | Banner visible, distinct from normal window; text in text/primary; not color alone (includes text label "Private") | TOL-COLOR, TOL-POS |
| TC-UI-PRIVATE-WINDOW-02 | FR-SEC-06 | Private window | Sidebar and address bar match normal window except banner | Only the banner and private indicator differ | TOL-PIXEL |
| TC-UI-PRIVATE-WINDOW-03 | FR-SEC-06 | Private window | Close-window confirmation or data-wipe message (F) | Copy states data is wiped on close | Visual |

#### ERROR-LAYOUT (shared, PRD 13.3)

| TC ID | PRD FR ID | Figma frame | Check | Expected | Tolerance |
|---|---|---|---|---|---|
| TC-UI-ERROR-LAYOUT-01 | FR-ERR-01 | All six `Error · …` frames | No decoration | No icon, icon circle, filled card or bordered list; one 1 px divider above the detail rows | Visual |
| TC-UI-ERROR-LAYOUT-02 | FR-ERR-02 | All six `Error · …` frames | Column and type | 480 px left-aligned column, slightly above centre; title Lethe/Display; rows with label text/tertiary and value text/secondary | TOL-POS, TOL-TYPE, TOL-COLOR |
| TC-UI-ERROR-LAYOUT-03 | FR-SEC-05 | Certificate and Diagnose frames | Failure values | state/danger only on failed values; the words state the failure without color | TOL-COLOR |
| TC-UI-ERROR-TAB-CRASHED-01 | FR-ERR-03 | Error · Tab crashed | Content | Reload primary, Close tab ghost; rows Address and Reason | TOL-POS, TOL-COLOR |

#### ERROR-NO-INTERNET (Figma frame: `Error · No internet`)

| TC ID | PRD FR ID | Figma frame | Check | Expected | Tolerance |
|---|---|---|---|---|---|
| TC-UI-ERROR-NO-INTERNET-01 | FR-ERR-01 | Error · No internet | Title and detail rows (D) | Title "No internet connection" in Lethe/Display; rows Network, Wi-Fi, Proxy, Error; no icon | TOL-TYPE, TOL-COLOR |
| TC-UI-ERROR-NO-INTERNET-02 | FR-ERR-01 | Error · No internet | Retry button (D, H, F, L) | Primary; loading shows spinner and disabled label | TOL-COLOR |

#### ERROR-PAGE-NOT-FOUND (Figma frame: `Error · Site can’t be reached`)

| TC ID | PRD FR ID | Figma frame | Check | Expected | Tolerance |
|---|---|---|---|---|---|
| TC-UI-ERROR-PAGE-NOT-FOUND-01 | FR-ERR-02 | Error · Site can’t be reached | Buttons and rows (D, F) | Retry primary, Go back and Search instead ghost; rows Address and Error; focus visible | TOL-COLOR |
| TC-UI-ERROR-PAGE-NOT-FOUND-02 | FR-ERR-02 | Error · Site can’t be reached | Long address | Address wraps inside the value column; no overflow past the card | TOL-POS |

#### ERROR-INSECURE-CONNECTION (Figma frame: `Error · Insecure connection`)

| TC ID | PRD FR ID | Figma frame | Check | Expected | Tolerance |
|---|---|---|---|---|---|
| TC-UI-ERROR-INSECURE-CONNECTION-01 | FR-SEC-05 | Error · Insecure connection | Go back (primary) and Advanced (ghost) | Go back is primary accent; Advanced ghost; order and focus match Figma | TOL-COLOR |
| TC-UI-ERROR-INSECURE-CONNECTION-02 | FR-SEC-05 | Error · Insecure connection | Title and certificate rows | No warning icon; title in text/primary; failed certificate values in state/danger | TOL-COLOR |
| TC-UI-ERROR-INSECURE-CONNECTION-03 | FR-NAV-07 | Error · Insecure connection | HTTP-only interstitial text | Copy names the host and states HTTP is unencrypted; no URL color cues only | Visual |
| TC-UI-ERROR-INSECURE-CONNECTION-04 | FR-NAV-07 | Error · Insecure connection | HTTP warning actions | Title "This connection isn’t secure"; Go back primary; "Continue to site" in the danger style; rows Address and Connection | TOL-COLOR |

### 3.9 Coverage check

| Figma frame | Cases | Covered states |
|---|---|---|
| Main / Sidebar Open | 13 | D, H, A, F, L, Em |
| Main / Sidebar Collapsed + Peek | 4 | D, H (peek), F |
| Overlay / Command Palette | 7 | D, A, Em |
| Overlay / Find in Page | 4 | D, E, Dis/Em |
| Sidebar / Tab Context Menu + States | 7 | D, H, F, A, Dis, L, E |
| Downloads | 5 | D, L, E, Em |
| History | 5 | D, H, F, Em |
| Bookmarks | 4 | D, A, H, F, Em, E |
| Add bookmark | 4 | D, F, Dis (no error state in Figma, GAP-11) |
| Site info | 4 | D, E, H, F |
| Share menu | 3 | D, F |
| Page actions | 3 | D, A, Dis |
| Permission prompt | 3 | D, H, F, E |
| Toasts | 4 | success, info, warning, error, stacked |
| Settings / General | 4 | D, F, Dis |
| Settings / Appearance | 4 | D, A |
| Settings / Privacy & Security | 4 | D, E, Em |
| Settings / Search | 3 | D, A, F, E |
| Settings / Sidebar & Tabs | 2 | D, A |
| Settings / Shortcuts | 3 | D, Visual (P2) |
| Settings / About | 3 | D, L, E |
| Onboarding / 1 Welcome | 3 | D, F |
| Onboarding / 2 Import | 3 | D, A, Dis, L, E |
| Onboarding / 3 Search & Default | 3 | D, A, F, E |
| Split view | 4 | D, F, H, A |
| AI assistant panel (dropped, DD-09) | 3 | D, H, F, Dis, Em |
| Picture in picture | 3 | H, D, F |
| Tab overview | 3 | D, F, A, Em |
| New Tab page | 4 | D, H, F, Em |
| Private window | 3 | D, F |
| Error · No internet | 2 | D, H, F, L |
| Error · Site can’t be reached | 2 | D, F |
| Error · Insecure connection | 3 | D, F |

Total: 33 frames, 129 visual cases (before 1.0.0). Added in §3.10: 21 frames, 22 visual cases. Added 2026-12-09 in §3.8: 4 shared error page cases. Added 2026-12-10: 1 sleeping tab case, 1 sidebar bookmarks case and 1 import by profile case. Frames with a state missing from Figma (e.g. error on Add bookmark) are marked GAP and not counted as passed.

---

### 3.10 Screens added for 1.0.0 (section `UI · v1.0.0 Tambahan`)

| TC ID | PRD FR ID | Figma frame | Check | Expected | Tolerance |
|---|---|---|---|---|---|
| TC-UI-PERFORMANCE-01 | FR-SET-09 | Settings / Performance | Default state | Two groups, default toggles, 30 minute select | TOL-POS, TOL-COLOR, TOL-TYPE |
| TC-UI-PROFILES-01 | FR-SET-10 | Settings / Profiles | Default state | Profile rows and backup rows | TOL-POS, TOL-COLOR, TOL-TYPE |
| TC-UI-DOWNLOADS-SETTINGS-01 | FR-SET-11 | Settings / Downloads | Default state | Location and after-download groups | TOL-POS, TOL-COLOR, TOL-TYPE |
| TC-UI-ARCHIVED-TABS-01 | FR-TAB-16 | Archived tabs | Default state | Grouped rows with Restore; search field above the groups | TOL-POS, TOL-COLOR, TOL-TYPE |
| TC-UI-TASK-MANAGER-01 | FR-TAB-15 | Task manager | Default state | Rows with memory, CPU, Sleep; Wake all | TOL-POS, TOL-COLOR, TOL-TYPE |
| TC-UI-CLEAR-DATA-01 | FR-HIS-03 | Adjust / U-15 · Browsing data | Default state | Storage totals, range and four checkboxes per PRD 13.2, site list with Remove | TOL-POS, TOL-COLOR, TOL-TYPE |
| TC-UI-CLOSE-TABS-01 | FR-TAB-17 | Dialog / Close multiple tabs | Default state | Scrim, Cancel and Close tabs | TOL-POS, TOL-COLOR, TOL-TYPE |
| TC-UI-NEW-PROFILE-01 | FR-SET-10 | Dialog / New profile | Default state | Name and copy-bookmarks option | TOL-POS, TOL-COLOR, TOL-TYPE |
| TC-UI-IMPORT-PROFILES-01 | FR-BKM-05 | Dialog / Import from browser | Separate profiles chosen | Two radio choices, indented checkbox rows with count and target, history box, Cancel and Import | TOL-POS, TOL-COLOR, TOL-TYPE |
| TC-UI-DELETE-PROFILE-01 | FR-SET-10 | Dialog / Delete profile | Default state | Warning text, Cancel and Delete | TOL-POS, TOL-COLOR, TOL-TYPE |
| TC-UI-SAVE-PASSWORD-01 | FR-SEC-07 | Dialog / Save password | Default state | Never, Not now, Save; "Saved securely on this device."; title says Update when the login exists | TOL-POS, TOL-COLOR, TOL-TYPE |
| TC-UI-AUTOFILL-01 | FR-SEC-07 | Dialog / Autofill password | Default state | Account list and Fill | TOL-POS, TOL-COLOR, TOL-TYPE |
| TC-UI-IMPORT-PROGRESS-01 | FR-ONB-02 | Onboarding / Import progress | Default state | Per-item status | TOL-POS, TOL-COLOR, TOL-TYPE |
| TC-UI-IMPORT-DONE-01 | FR-ONB-02 | Onboarding / Import done | Default state | Counts and Continue | TOL-POS, TOL-COLOR, TOL-TYPE |
| TC-UI-IMPORT-FAILED-01 | FR-ONB-02 | Onboarding / Import failed | Default state | Failed item, Skip, Try again | TOL-POS, TOL-COLOR, TOL-TYPE |
| TC-UI-CERT-ADVANCED-01 | FR-SEC-05 | Error · Insecure connection · Advanced | Default state | Go back stays primary | TOL-POS, TOL-COLOR, TOL-TYPE |
| TC-UI-DIAGNOSE-01 | FR-ERR-04 | Error · No internet · Diagnose | Default state | Rows with results, DNS lookup marked Failed in words and color; Run again | TOL-POS, TOL-COLOR, TOL-TYPE |
| TC-UI-ARCHIVED-EMPTY-01 | FR-TAB-16 | Archived tabs · Empty | Default state | Title and empty message | TOL-POS, TOL-COLOR, TOL-TYPE |
| TC-UI-PASSWORDS-01 | FR-SEC-07 | Passwords | Default state | Search, saved logins with masked password, Copy, Edit, Add password | TOL-POS, TOL-COLOR, TOL-TYPE |
| TC-UI-EDIT-PASSWORD-01 | FR-SEC-07 | Dialog / Edit password | Default state | Site, username, masked password with Show; Delete, Cancel, Save | TOL-POS, TOL-COLOR, TOL-TYPE |
| TC-UI-TOP-ADDRESS-BAR-01 | FR-NAV-09 | Main / Address Bar on Top | Default state (the only layout) | Toolbar is the first row of the content card: Back, Forward, Reload, address with full URL, bookmark, downloads, share, more; the sidebar has window buttons, toggle, pins, tabs and the footer only | TOL-POS, TOL-COLOR, TOL-TYPE |
| TC-UI-TOP-ADDRESS-BAR-02 | FR-NAV-09 | History, Bookmarks, Archived tabs, Task manager, Passwords, Tab overview | Page under the toolbar | The page starts under the toolbar divider; `lethe://` address with the Lethe mark (Tab overview keeps the tab's URL) | TOL-POS ±1 px |
| TC-UI-TOP-ADDRESS-BAR-03 | FR-NAV-09 | Site info, Permission prompt, Add bookmark, Downloads, Share menu, Page actions | Popover anchor | Top edge 4 px under the toolbar; aligned with the lock icon or the opening button | TOL-POS ±2 px |
| TC-UI-APPEARANCE-ADDRESS-01 | FR-SET-14 | Settings / Appearance | Default state | Address bar group: Show full URL switch only (no position control) | TOL-POS, TOL-COLOR, TOL-TYPE |
| TC-UI-CRASH-REPORTS-01 | FR-SEC-08 | Onboarding / 4 Privacy | Default state | One switch for crash reports, off | TOL-POS, TOL-COLOR, TOL-TYPE |

Added 2026-12-09: the last six rows above.

## 4. Interaction and UX tests

### 4.1 Keyboard-only navigation per surface

Every surface must be fully operable without a mouse. Test with Full Keyboard Access on (System Settings › Keyboard › Keyboard navigation).

| Surface | Entry key | Required keyboard path | Exit | Test ID |
|---|---|---|---|---|
| Main window | Cmd+L | Header toolbar (Back, Forward, Reload, address bar, bookmark, downloads, share, more; order to be re-measured after the 2026-12-10 move) → tab list → pinned tiles → new tab → content | Esc returns focus to content | TC-UX-KB-MAIN-01 |
| Sidebar (expanded) | Cmd+S (revised by Kay 2026-12-09) | Toggle (hidden while Auto-hide is Never) → pinned → tab list (Up/Down) | Esc returns to content | TC-UX-KB-SIDEBAR-01 |
| Sidebar (peek) | Keyboard reveal shortcut (to define) | Peek reachable without pointer; Tab enters sidebar | Esc or leaving focus collapses peek | TC-UX-KB-PEEK-01 |
| Command palette | Cmd+K | Input → results (Up/Down) → Enter / Cmd+Enter → Esc | Esc closes; focus returns to prior element | TC-UX-KB-PALETTE-01 |
| Tab context menu | Keyboard menu key or Shift+F10 on tab row | Up/Down, Enter, Esc | Focus returns to tab row | TC-UX-KB-CTX-01 |
| Find in page | Cmd+F | Field → Shift+Tab to prev/next → close | Esc closes, focus to content | TC-UX-KB-FIND-01 |
| Downloads popover | Keyboard shortcut (to define) or toolbar button | Rows → action buttons (Retry, Show in Finder, Clear) | Esc | TC-UX-KB-DL-01 |
| History page | Cmd+Y (P2) | Search → list rows → remove | Cmd+W closes tab | TC-UX-KB-HIS-01 |
| Bookmarks page | Settings or menu | Folder list → rows → edit/delete | Esc / close | TC-UX-KB-BKM-01 |
| Add bookmark popover | Cmd+D | Name → folder → Save / Cancel / Remove | Esc cancels | TC-UX-KB-ADDBKM-01 |
| Site info | Click lock (or keyboard activation of lock) | Rows → site settings link | Esc | TC-UX-KB-SITE-01 |
| Share menu | Menu key | Items in order | Esc | TC-UX-KB-SHARE-01 |
| Page actions | Menu key / button | Items, zoom controls | Esc | TC-UX-KB-PAGE-01 |
| Permission prompt | Auto-focus on open | Block (default) → Allow → Dismiss | Dismiss | TC-UX-KB-PERM-01 |
| Toasts | Not focusable by default | Action button of update banner reachable via Tab after toast announced | Dismiss icon | TC-UX-KB-TOAST-01 |
| Settings window | Cmd+, | Nav list (Up/Down) → content controls → Tab | Cmd+W | TC-UX-KB-SET-01 |
| Onboarding | Launch | Welcome → Import → Search & Default → Privacy; Skip available at each step | Finish | TC-UX-KB-ONB-01 |
| Split view | Shortcut (to define) | Focus pane A → pane B → divider (Left/Right arrows move divider) | Exit split | TC-UX-KB-SPLIT-01 |
| AI assistant panel (DROPPED, N/A) | N/A | N/A | N/A | TC-UX-KB-AI-01 (N/A) |
| PiP | Button | Play/pause → close → return | Esc (to define) | TC-UX-KB-PIP-01 |
| Tab overview | Cmd+Shift+A | Search → cards (arrow keys grid) → Enter | Esc | TC-UX-KB-TABOV-01 |
| New Tab page | Cmd+T | Address/search field → tiles (arrow keys) → Enter | Cmd+L | TC-UX-KB-NTP-01 |
| Error pages | Load | Retry → Go back / Advanced | — | TC-UX-KB-ERR-01 |

Pass criteria: every row reaches and operates every control with keyboard alone; no focus trap except modal popovers (which trap intentionally and release on Esc).

### 4.2 Focus order and focus ring visibility

| Test ID | Check | Expected | Tolerance / method |
|---|---|---|---|
| TC-UX-FOCUS-01 | Focus ring presence on all focusable controls | 2 px accent (`#F4F4F5`) outline, 2 px offset; contrast vs bg/base 17.54:1, vs bg/elevated 14.42:1 (pass 3:1) | Pixel sample at ring pixels; TOL-COLOR |
| TC-UX-FOCUS-02 | Focus ring on text input | Ring replaces border (no double ring) | Visual |
| TC-UX-FOCUS-03 | Focus order in each modal | DOM order equals visual order (top-left to bottom-right) | Tab-order dump via AX tree (`Accessibility.getFullAXTree`) |
| TC-UX-FOCUS-04 | Focus restore | After closing palette, popover, menu, focus returns to trigger | Scripted test |
| TC-UX-FOCUS-05 | Focus not hidden by sidebar peek | Focus moving into peek reveals peek; leaving collapses | Scripted |
| TC-UX-FOCUS-06 | Focus ring not clipped by overflow | Ring visible at card edges and tile edges | Visual at 2x |

### 4.3 Shortcut discoverability

| Test ID | Check | Expected |
|---|---|---|
| TC-UX-SC-01 | Every shortcut in PRD appears in native menu bar (FR-MENU-05) | Menu item shows shortcut glyph |
| TC-UX-SC-02 | Command palette shows hints for commands with shortcuts (FR-CMD-03) | Right-aligned hint text |
| TC-UX-SC-03 | Settings › Shortcuts lists all shortcuts | Match count with menu (diff script) |
| TC-UX-SC-04 | Tooltips on icon-only controls show shortcut when one exists | e.g. New tab shows "New tab ⌘T" |
| TC-UX-SC-05 | Conflicts | No two actions share a shortcut; GAP-10 closed 2026-12-03 (palette = Cmd+K, sidebar = Cmd+S since 2026-12-09) |

### 4.4 Animation

| Test ID | Check | Expected | Method |
|---|---|---|---|
| TC-UX-ANIM-01 | Sidebar collapse duration | 150–250 ms (target 200 ms), ease-out | Record at 240 fps (`screencapture -V` or Instruments Core Animation) |
| TC-UX-ANIM-02 | Sidebar peek in/out | 150–250 ms each direction; peek out delay ≤ 150 ms after pointer leaves | Timed capture |
| TC-UX-ANIM-03 | Frame rate during collapse/peek | ≥ 58 fps average; no frame > 33 ms (TOL-FPS) | Instruments Animation Hitches |
| TC-UX-ANIM-04 | Palette open | Visible ≤ 100 ms after shortcut (NFR-PERF-02); animation ≤ 150 ms | Timed capture |
| TC-UX-ANIM-05 | Tab switch feedback | ≤ 100 ms to visual change (NFR-PERF-02) | Timed capture |
| TC-UX-ANIM-06 | Spinner | Continuous, no stutter at 60 fps | Visual |
| TC-UX-ANIM-07 | No animation on Find-in-page highlight updates (immediate) | Immediate update, no flicker | Visual |

### 4.5 Drag and drop

| Test ID | Check | Expected |
|---|---|---|
| TC-UX-DND-01 | Reorder tabs within list (FR-TAB-06) | Drop indicator 2 px accent line; order persists after relaunch (FR-TAB-10) |
| TC-UX-DND-02 | Drag normal → pinned area | Tile appears in pinned grid; pinned state set |
| TC-UX-DND-03 | Drag pinned → normal area | Unpins; appears at drop position |
| TC-UX-DND-04 | Drag cancel (Esc or drop outside) | Original order restored; no state change |
| TC-UX-DND-05 | Drag link from page to tab list | Opens new tab at drop position (if specified; otherwise to define) |
| TC-UX-DND-06 | Reduced motion | Drag still works; no spring animation (§5.5) |

### 4.6 Resize behavior

Each window size is tested in normal and collapsed sidebar mode, light/dark-independent (dark only).

| Window size | Sidebar | Test IDs | Expected |
|---|---|---|---|
| 720x480 (minimum) | Open | TC-UX-RESIZE-720-01 | Sidebar 260 px; content ≥ 440 px; address bar URL truncates; tab titles truncate; Settings scrolls |
| 720x480 | Collapsed | TC-UX-RESIZE-720-02 | Toolbar fits; no clipped controls |
| 1280x800 | Open | TC-UX-RESIZE-1280-01 | Matches Figma scale with no layout shift |
| 1512x982 (Figma frame size) | Open | TC-UX-RESIZE-1512-01 | Pixel match to Figma frame (TOL-PIXEL) |
| 2560x1440 | Open | TC-UX-RESIZE-2560-01 | Sidebar stays 260 px; content grows; no stretched text |
| All sizes | Resize drag | TC-UX-RESIZE-ALL-01 | No flicker; content reflows within one frame; sidebar width constant |

Minimum window 720x480 (PRD 13.4).

### 4.7 Truncation and ellipsis

| Test ID | Element | Input | Expected |
|---|---|---|---|
| TC-UX-TRUNC-01 | Tab title | 200-char title | One line, ellipsis at end, tooltip full title |
| TC-UX-TRUNC-02 | URL in address bar | 300-char URL with long path | One line; host always visible; path truncated end; no wrap (GAP-02) |
| TC-UX-TRUNC-03 | Pinned tile title | Long title | Tile shows favicon only; title in tooltip; no overflow |
| TC-UX-TRUNC-04 | Download filename | 180-char name | Middle truncation keeps extension (`very-long…name.pdf`) |
| TC-UX-TRUNC-05 | Bookmark name | 120 chars | Single line, ellipsis |
| TC-UX-TRUNC-06 | Address in error page detail row | 63-char label | Wraps inside the value column; no overflow past card |
| TC-UX-TRUNC-07 | Palette result | Long URL + title | Title one line; URL truncated end |

### 4.8 RTL and long Unicode titles

| Test ID | Input | Expected |
|---|---|---|
| TC-UX-I18N-01 | Arabic title (RTL) | Title aligned right in RTL context; ellipsis at logical end; no broken bidi punctuation |
| TC-UX-I18N-02 | Hebrew mixed with Latin URL | URL remains LTR inside RTL title; no reordering in host |
| TC-UX-I18N-03 | CJK title (no spaces) | Breaks at character boundaries when truncating; no overflow |
| TC-UX-I18N-04 | Combining marks / zero-width joiner emoji | No visual glitch; truncation does not split grapheme clusters |
| TC-UX-I18N-05 | Emoji in title | Renders with system emoji font; line height unchanged (Body 13/18) |
| TC-UX-I18N-06 | Layout mirroring | Sidebar stays on left in LTR UI; RTL UI language mirroring is out of MVP scope unless language setting lists RTL; mark result as N/A if no RTL UI language exists |

### 4.9 Empty states

Empty state summary (each must have an icon-free or 20 px Lucide icon, one line of Body text/secondary, and optional action):

| Surface | Empty state | Test ID |
|---|---|---|
| Tab list (no tabs, edge case during session restore) | "No tabs open" plus New tab action | TC-UX-EMPTY-01 |
| Pinned area | Hidden when empty (no placeholder tile) | TC-UX-EMPTY-02 |
| Downloads | "No downloads" | TC-UX-EMPTY-03 |
| History search | "No matching history" | TC-UX-EMPTY-04 |
| Bookmarks folder | "No bookmarks in this folder" | TC-UX-EMPTY-05 |
| Palette | "No results" | TC-UX-EMPTY-06 |
| New Tab favorites | "Add favorite" tile | TC-UX-EMPTY-07 |
| Tab overview no match | "No tabs match" | TC-UX-EMPTY-08 |
| Site exceptions | "No site exceptions" | TC-UX-EMPTY-09 |

---

## 5. Accessibility (NFR-A11Y-01)

NFR-A11Y-01: full keyboard operation; VoiceOver labels on all icon-only controls; contrast WCAG 2.2 AA (text 4.5:1, UI 3:1).

### 5.1 VoiceOver labels for icon-only controls

Test: each control has accessible name, role and (if stateful) value. Verify with VoiceOver (VO+Arrow) and `Accessibility.getFullAXTree` in the chrome WebView.

| # | Control | Surface | Required label (AXLabel) | Role | State/value |
|---|---|---|---|---|---|
| 1 | Back | Main toolbar | "Back" | button | disabled when no history |
| 2 | Forward | Main toolbar | "Forward" | button | disabled when no forward |
| 3 | Reload / Stop | Main toolbar | "Reload" / "Stop loading" | button | label switches with loading state |
| 4 | Sidebar toggle | Main toolbar | "Show sidebar" / "Hide sidebar" | button | expanded/collapsed |
| 5 | New tab | Sidebar | "New tab" | button | — |
| 6 | Tab close (hover) | Tab row | "Close tab <title>" | button | — |
| 7 | Security indicator | Address bar | "Connection secure" / "Connection not secure" / "Certificate invalid" | button (opens site info) | — |
| 8 | Pin/unpin tile | Pinned grid | "<title>, pinned tab" | button | "Muted"/"Playing audio" as value |
| 9 | Muted indicator | Tab row | "Muted" (or part of tab label) | image or button | — |
| 10 | Audio indicator | Tab row | "Playing audio" | image | — |
| 11 | Loading spinner | Tab row | "Loading" (live region on change) | progress indicator | — |
| 12 | Unread dot | Pinned tile | "Unread" | image | — |
| 13 | Find: previous | Find bar | "Previous match" | button | — |
| 14 | Find: next | Find bar | "Next match" | button | — |
| 15 | Find: close | Find bar | "Close find" | button | — |
| 16 | Find: case-sensitive toggle | Find bar | "Match case" | toggle button | pressed state |
| 17 | Download row: pause | Downloads | "Pause <filename>" | button | — |
| 18 | Download row: resume | Downloads | "Resume <filename>" | button | — |
| 19 | Download row: cancel | Downloads | "Cancel <filename>" | button | — |
| 20 | Download row: retry | Downloads | "Retry <filename>" | button | — |
| 21 | Downloads button | Toolbar | "Downloads" | button | count of active downloads |
| 22 | Page actions | Toolbar | "Page actions" | button | — |
| 23 | Bookmark (star) | Address bar | "Bookmark this page" / "Edit bookmark" | toggle | bookmarked state |
| 24 | Share | Toolbar | "Share" | button | — |
| 25 | Remove history entry | History row | "Remove <title> from history" | button | — |
| 26 | Bookmark edit | Bookmarks row | "Edit <name>" | button | — |
| 27 | Bookmark delete | Bookmarks row | "Delete <name>" | button | — |
| 28 | Permission Allow / Block / Dismiss | Permission prompt | Visible text labels (no icon-only) | button | — |
| 29 | Toast dismiss | Toast | "Dismiss notification" | button | — |
| 30 | Split divider | Split view | "Split divider" | slider or separator | value = pane ratio |
| 31 | PiP play/pause | PiP | "Play" / "Pause" | button | state |
| 32 | PiP close | PiP | "Close picture in picture" | button | — |
| 33 | PiP return | PiP | "Return to tab" | button | — |
| 34 | Tile favicon fallback (New Tab) | New Tab | "<site name>" (not "image") | button | — |
| 35 | Add favorite tile | New Tab | "Add favorite" | button | — |
| 36 | Tab overview close card | Tab overview | "Close <title>" | button | — |
| 37 | Zoom out / in / reset | Page actions | "Zoom out" / "Zoom in" / "Reset zoom" | button | zoom percent as value |
| 38 | Sidebar peek handle | Peek | "Sidebar" | region | expanded/collapsed |
| 39 | Clear data (Settings) | Settings | Visible text label | button | — |
| 40 | Logo | About | "Lethe" (decorative: hidden) | image | — |

Pass: each row has a non-empty AXLabel matching the table within wording tolerance, role matches, and VoiceOver announces the state.

### 5.2 Contrast checks

Method: WCAG 2.x relative luminance, `L = 0.2126 R + 0.7152 G + 0.0722 B` on linearized sRGB; ratio = (L1 + 0.05) / (L2 + 0.05). Computed with a Python script on the Lethe tokens (values below are real outputs, rounded to 2 dp). AA: normal text 4.5:1; UI component boundaries and focus indicators 3:1 (WCAG 1.4.11). Decorative borders are exempt.

**Text pairs**

| Foreground | Background | Ratio | Requirement | Result |
|---|---|---|---|---|
| text/primary #F4F4F5 | bg/base #0E0E10 | 17.54:1 | 4.5:1 | PASS |
| text/primary #F4F4F5 | bg/sidebar #141416 | 16.74:1 | 4.5:1 | PASS |
| text/primary #F4F4F5 | bg/surface #1A1A1D | 15.80:1 | 4.5:1 | PASS |
| text/primary #F4F4F5 | bg/elevated #222226 | 14.42:1 | 4.5:1 | PASS |
| text/secondary #A1A1AA | bg/base #0E0E10 | 7.52:1 | 4.5:1 | PASS |
| text/secondary #A1A1AA | bg/sidebar #141416 | 7.18:1 | 4.5:1 | PASS |
| text/secondary #A1A1AA | bg/surface #1A1A1D | 6.77:1 | 4.5:1 | PASS |
| text/secondary #A1A1AA | bg/elevated #222226 | 6.18:1 | 4.5:1 | PASS |
| text/tertiary #96969F | bg/base #0E0E10 | 6.58:1 | 4.5:1 | PASS |
| text/tertiary #96969F | bg/sidebar #141416 | 6.27:1 | 4.5:1 | PASS |
| text/tertiary #96969F | bg/surface #1A1A1D | 5.92:1 | 4.5:1 | PASS |
| text/tertiary #96969F | bg/elevated #222226 | 5.40:1 | 4.5:1 | PASS |
| text/tertiary #96969F | bg/active #2A2A2F | 4.87:1 | 4.5:1 | PASS |
| danger #FF6B6B | bg/base #0E0E10 | 6.95:1 | 4.5:1 | PASS |
| danger #FF6B6B | bg/sidebar #141416 | 6.63:1 | 4.5:1 | PASS |
| danger #FF6B6B | bg/surface #1A1A1D | 6.26:1 | 4.5:1 | PASS |
| danger #FF6B6B | bg/elevated #222226 | 5.71:1 | 4.5:1 | PASS |
| success #5BD98A | bg/base #0E0E10 | 10.78:1 | 4.5:1 | PASS |
| success #5BD98A | bg/sidebar #141416 | 10.28:1 | 4.5:1 | PASS |
| success #5BD98A | bg/surface #1A1A1D | 9.70:1 | 4.5:1 | PASS |
| success #5BD98A | bg/elevated #222226 | 8.86:1 | 4.5:1 | PASS |
| warning #F2B84B | bg/base #0E0E10 | 10.77:1 | 4.5:1 | PASS |
| warning #F2B84B | bg/sidebar #141416 | 10.28:1 | 4.5:1 | PASS |
| warning #F2B84B | bg/surface #1A1A1D | 9.70:1 | 4.5:1 | PASS |
| warning #F2B84B | bg/elevated #222226 | 8.86:1 | 4.5:1 | PASS |
| Button label bg/base #0E0E10 | accent fill #F4F4F5 | 17.54:1 | 4.5:1 | PASS |

**UI component pairs (3:1)**

| Foreground | Background | Ratio | Requirement | Result |
|---|---|---|---|---|
| accent #F4F4F5 (focus ring) | bg/base #0E0E10 | 17.54:1 | 3:1 | PASS |
| accent #F4F4F5 (focus ring) | bg/elevated #222226 | 14.42:1 | 3:1 | PASS |
| accent #F4F4F5 (active indicator) | bg/sidebar #141416 | 16.74:1 | 3:1 | PASS |
| border/default #34343A (input/control boundary) | bg/base #0E0E10 | 1.56:1 | 3:1 | **FAIL** |
| border/default #34343A | bg/sidebar #141416 | 1.49:1 | 3:1 | **FAIL** |
| border/default #34343A | bg/surface #1A1A1D | 1.40:1 | 3:1 | **FAIL** |
| border/default #34343A | bg/elevated #222226 | 1.28:1 | 3:1 | **FAIL** |
| border/subtle #242428 | any bg | 1.03–1.25:1 | exempt (decorative) | N/A |
| Active tab fill bg/elevated #222226 | bg/surface #1A1A1D | 1.10:1 | 3:1 for state identification | **FAIL** (state relies on fill alone; add accent indicator) |

**Not in token set (disabled text)**

| Foreground | Background | Ratio | Requirement | Result |
|---|---|---|---|---|
| text/disabled #46464D (not a Lethe variable; referenced in brief) | bg/base #0E0E10 | 2.06:1 | exempt under WCAG 1.4.3 (inactive UI) | Exempt, but verify text is not the only way to read the state |
| text/disabled #46464D | bg/sidebar #141416 | 1.97:1 | exempt | Exempt |
| text/disabled #46464D | bg/surface #1A1A1D | 1.86:1 | exempt | Exempt |
| text/disabled #46464D | bg/elevated #222226 | 1.69:1 | exempt | Exempt |

**Failing pairs and fixes (honest result)**

Four pairs fail AA as currently designed. Required actions:

| Failing pair | Where used | Proposed fix | Re-computed ratio (proposal) |
|---|---|---|---|
| text/tertiary #96969F | Captions, group headers, placeholders, empty-state text | Updated in Figma; verify app uses current token | 4.87:1 minimum on the five tested backgrounds |
| border/default #34343A as control boundary | Input fields, checkbox/toggle outlines, segmented controls | Use `#6C6C70` for control boundaries (keep `#34343A` for decorative dividers), or add 2 px focus/selected state | #6C6C70: 3.69 (base), 3.52 (sidebar), 3.32 (surface), 3.03 (elevated): all ≥ 3:1 |
| bg/elevated active-tab fill vs surface | Active tab row | Add 2 px accent indicator bar (accent vs sidebar 16.74:1) and text/primary label | Indicator passes 3:1 |
| text/disabled #46464D | Disabled controls | Exempt by WCAG, but flag: disabled state must be distinguishable by more than color (e.g. reduced opacity plus disabled cursor and aria-disabled) | Exempt |

Rule: no build sign-off while any text/tertiary usage remains for essential content. Decorative use of tertiary is allowed only if the text is redundant to another label.

### 5.3 Reduced motion

| Test ID | Setting | Expected |
|---|---|---|
| TC-A11Y-MOTION-01 | System "Reduce motion" on (`NSWorkspace.accessibilityDisplayShouldReduceMotion`) | Sidebar collapse/peek cross-fade (≤ 100 ms) instead of slide; no spring; spinner still animates (indicates progress; continuous but slowed, 1 rev/s) |
| TC-A11Y-MOTION-02 | Reduce motion on | Palette opens without scale transform; toasts fade only |
| TC-A11Y-MOTION-03 | Reduce motion off | Timings per TC-UX-ANIM-01..05 |

### 5.4 Increased contrast

| Test ID | Setting | Expected |
|---|---|---|
| TC-A11Y-CONTRAST-01 | System "Increase contrast" on (`accessibilityDisplayShouldIncreaseContrast`) | Border/default and border/subtle promoted to `#6C6C70` (control boundary) and `#34343A` (dividers); text/tertiary promoted to text/secondary. Token set for increased contrast must be defined in Figma (GAP-12). Tokens defined in Figma as `color/hc/*` (2026-12-04); verify in app. |
| TC-A11Y-CONTRAST-02 | Increase contrast on | Focus ring stays 2 px accent; no reduction in ring width |

### 5.5 Keyboard, pointer and other

- Pointer targets: minimum 24x24 pt for icon buttons (WCAG 2.5.8 target size minimum 24x24 CSS px): TC-A11Y-TARGET-01.
- Status messages (download done, update found, import done) announced via live region at polite priority: TC-A11Y-LIVE-01.
- Color is not the only indicator: unread dot has also an accessible label; error states have text; security indicator has icon and label.
- Timing: no auto-dismiss for error toasts (WCAG 2.2.1): TC-A11Y-TIME-01 (cross-reference TC-UI-TOASTS-03).

### 5.6 Zoom and Dynamic Type

- Dynamic Type: not applicable. macOS apps do not use Dynamic Type; text sizes are fixed by the 6 Lethe text styles (DS-08). Note recorded in the log.
- Page zoom (FR-MENU-04) applies to page content only; chrome zoom is out of MVP scope. Verify chrome does not scale with page zoom: TC-A11Y-ZOOM-01.
- macOS display scaling ("Larger text" not applicable): verify chrome at Default and "More space" scaling for 1512x982 with no clipped controls: TC-A11Y-ZOOM-02.

---

## 6. Usability test script

### 6.1 Participants and setup

| ID | Participant | Profile | Session |
|---|---|---|---|
| P1 | Kay | Product owner; knows the design | Dry run only; excluded from SUS average |
| P2 | Participant 2 | Knowledge worker on Mac | To recruit |
| P3 | Participant 3 | Designer on Mac | To recruit |
| P4 | Participant 4 | Developer on Mac | To recruit |
| P5 | Participant 5 | Arc/Dia user (U2) | To recruit |

Target: 5 participants total (Kay + 4). Kay's session is a pilot; results are reported separately. No results are recorded in this document; §8 log is empty.

Setup: build candidate at M2+ on a Mac (Apple Silicon, macOS 14+), default profile, Lethe with no imported data, screen recording with consent, think-aloud protocol. Facilitator reads the task text verbatim and does not help unless the participant is stuck for 60 s.

### 6.2 Tasks

| # | Task (verbatim to participant) | Success criteria | Time target | Measures |
|---|---|---|---|---|
| T1 | "Open the site example.com." | Page loads in the active tab; address bar shows the URL; no error | ≤ 20 s | Success, time, errors |
| T2 | "Pin this tab so it stays in the sidebar." | Tab appears in the pinned grid; still pinned after switching tabs | ≤ 30 s | Success, time, method (context menu vs drag) |
| T3 | "Find the word 'install' on this page." | Find bar opens; match count shown; next/prev moves to a match; closed with Esc | ≤ 30 s | Success, time, shortcut used or not |
| T4 | "Download the file in this page and show it in Finder." | Download completes to ~/Downloads; Show in Finder opens Finder at the file | ≤ 90 s | Success, time, time to find downloads UI |
| T5 | "Change the search engine to DuckDuckGo." | Settings › Search shows DuckDuckGo as default; a search from the address bar uses it | ≤ 60 s | Success, time, navigation path |

Task environment notes: T1–T5 use neutral test pages prepared by the facilitator (a test page with a download link and a long body of text). Pages must not require login.

Scoring: task success = 1 (completed unaided), 0.5 (completed with a hint), 0 (not completed in 2x time target). Report success rate, median time per task, and error count.

### 6.3 Post-task questionnaire

Post-session SUS (System Usability Scale) questionnaire, 10 items, 5-point Likert (1 strongly disagree, 5 strongly agree). Standard SUS scoring: odd items (1,3,5,7,9) score minus 1; even items (2,4,6,8,10) score 5 minus response; sum × 2.5 gives 0–100.

| # | Item |
|---|---|
| Q1 | I think that I would like to use this browser frequently. |
| Q2 | I found the browser unnecessarily complex. |
| Q3 | I thought the browser was easy to use. |
| Q4 | I think that I would need the support of a technical person to be able to use this browser. |
| Q5 | I found the various functions in this browser were well integrated. |
| Q6 | I thought there was too much inconsistency in this browser. |
| Q7 | I would imagine that most people would learn to use this browser very quickly. |
| Q8 | I found the browser very cumbersome to use. |
| Q9 | I felt very confident using the browser. |
| Q10 | I needed to learn a lot of things before I could get going with this browser. |

Additional open questions (after SUS): (a) What was the hardest thing? (b) Did the sidebar feel docked or floating? (c) Did you notice the security indicator and what did you think it meant?

Results: none recorded. Scores, quotes and times are filled in §8 only after the sessions.

---

## 7. Known design gaps (must fix before build sign-off)

Found in design audit. Each is a blocker for the related test cases. Status: open.

| GAP ID | Gap | Where (Figma frame) | Affected FR | Required fix | Blocks TC | Severity |
|---|---|---|---|---|---|---|
| GAP-01 | CLOSED in Figma & M1/M2 chrome: empty-square favicons and tiles use Lucide `globe` fallback | Sidebar / Tab Context Menu + States; Main / Sidebar Open | FR-TAB-03, FR-NAV-06 | Fallback glyph (Lucide `globe`, 1.5 px stroke, text/secondary on bg/elevated) for missing favicon; same for New Tab tiles | TC-UI-MAIN-SIDEBAR-OPEN-05, TC-UI-SIDEBAR-TAB-CONTEXT-MENU-STATES-07 | S2 (closed) |
| GAP-02 | CLOSED in Figma & M2 chrome (`4437281`): address bar single-line end ellipsis + tooltip | Main / Sidebar Open | FR-NAV-01, FR-NAV-03 | Single line URL style 13/18; host visible; path truncated end (`#address-input:not(:focus)` ellipsis + title tooltip) | TC-UI-MAIN-SIDEBAR-OPEN-11, TC-UX-TRUNC-02 | S2 (closed) |
| GAP-03 | Broken-looking hero in Main frames; Onboarding uses the centered app icon | Onboarding / 1 Welcome | FR-ONB-01 | Replace with final artwork or neutral vector mark on bg/surface; no broken-image glyph | TC-UI-ONBOARDING-1-WELCOME-02 | S3 |
| GAP-04 | Large dead space on short Settings screens (About, General, Sidebar & Tabs) | Settings / * | FR-SET-01, FR-SET-07 | Define min content height or group short screens; anchor footer; no stretched rows | TC-UI-SETTINGS-ABOUT-03 | S3 |
| GAP-05 | CLOSED in Figma & M1/M2 chrome: 2 px accent indicator + text/primary label added on active tab | Sidebar / Tab Context Menu + States; Main / Sidebar Open | FR-TAB-02 (requires AA contrast) | Add 2 px accent indicator and text/primary label; keep fill as secondary cue (frame naming note remains) | TC-UI-MAIN-SIDEBAR-OPEN-04, TC-UI-SIDEBAR-TAB-CONTEXT-MENU-STATES-04 | S1 (closed in app; frame rename minor) |
| GAP-06 | CLOSED in Figma & M2 chrome (`4437281`): collapsed peek floating card with `--shadow-popover`, `border/default`, dismiss on leave/backdrop | Main / Sidebar Collapsed + Peek | FR-TAB-08 | Peek uses overlay elevation and shadow token, no docked seam, narrower affordances; dismiss on pointer leave | TC-UI-MAIN-SIDEBAR-COLLAPSED-PEEK-03 | S2 (closed) |
| GAP-07 | CLOSED in Figma & M2 chrome (`c28ff9b`, `4437281`): New Tab tiles show 6 distinct Lucide icons & VoiceOver labels | New Tab page | FR-ADV-04 | Add favicon or fallback glyph per tile; VoiceOver labels per §5.1 #34 | TC-UI-NEW-TAB-PAGE-02 | S2 (closed) |
| GAP-08 | CLOSED 2026-12-03: final logo `cora-crescent` applied in Figma (was: logo not final, A6) | Settings / About; app icon; Onboarding | FR-SET-07 | Final logo = cora-crescent set; checksum vs files in cora-crescent/ | TC-UI-SETTINGS-ABOUT-01, DS-16 | S3 (closed) |
| GAP-09 | Content card radius 14 in PRD §8 is not a token (radius scale 4/6/8/12/16/full) | All Main frames | FR-NAV, DS-06, DS-12 | RESOLVED 2026-12-04: radius 12 (`radius/lg`) applied in Figma (recommended default); PRD §8 to be updated | DS-06, DS-12 | S2 |
| GAP-10 | REVISED 2026-12-09 (sidebar Cmd+S, Save page Cmd+Shift+S). Earlier: CLOSED 2026-12-03 (Kay confirmed B-07): palette Cmd+K, sidebar Cmd+Shift+S, Cmd+T new tab, Cmd+S Save page. Original conflict: Cmd+T opens new tab (FR-TAB-01) and also opens command palette (FR-CMD-01); Cmd+S toggled sidebar (FR-TAB-08) and Save page exists in page actions (FR-MENU-01) | Settings / Shortcuts; Overlay / Command Palette; Main | FR-CMD-01, FR-TAB-01, FR-TAB-08, FR-MENU-01 | Decide one binding per action; palette on Cmd+K only; sidebar toggle on another key (e.g. Cmd+Shift+S, or Cmd+\ ); keep Cmd+S for Save | TC-UI-OVERLAY-COMMAND-PALETTE-01, TC-UI-SETTINGS-SHORTCUTS-02, TC-UX-SC-05 | S1 |
| GAP-11 | Missing error and loading states in several frames (Add bookmark, Site info loading, Downloads popover offline) | Add bookmark; Site info | FR-BKM-01, FR-SEC-01 | Design states or mark n/a in Figma | TC-UI-ADD-BOOKMARK-03 | S3 |
| GAP-12 | CLOSED in Figma & app (`4437281`): `color/border/control` (`#6C6C70`) applied across controls/buttons/error pages + `prefers-contrast: more` & `prefers-reduced-motion: reduce` | Design System variables | NFR-A11Y-01 | APPLIED in Figma & chrome: `--color-border-control`, `--color-focus-ring`, `@media (prefers-contrast: more)` | §5.2, TC-A11Y-CONTRAST-01 | S1 (closed) |
| GAP-13 | No Figma frames for FR-ERR-03 (crashed tab) and FR-TAB-12 (tab discard) and FR-MENU-05 (native menu) | — | FR-ERR-03, FR-TAB-12, FR-MENU-05 | Design crashed-tab page (FR-ERR-03 P1) before M1 exit; FR-TAB-12 and FR-MENU-05 need no frame but need reference | TC-UI for FR-ERR-03 (TC-UI-ERROR-TAB-CRASHED-01 added 2026-12-09) | S2 |
| GAP-14 | Frame list in PRD sets FR-NAV-07 frame to "Error · Insecure connection", but HTTPS-first try is not a screen | FR-NAV-07 | — | Keep frame reference; add a note that FR-NAV-07 is behavioral | TC-UI-ERROR-INSECURE-CONNECTION-03 | S3 |
| GAP-15 | CLOSED 2026-12-09: Kay chose Cmd+S for the sidebar; Figma already matches, documents updated | Settings / Shortcuts; Page actions; Command Palette | FR-TAB-08, FR-MENU-01 | Revert Figma to B-07 | TC-UI-SETTINGS-SHORTCUTS-02 | S1 |
| GAP-16 | CLOSED 2026-12-09: usage-data switch removed; crash reports kept, off by default (FR-SEC-08) | Onboarding / 4 Privacy; Settings / Privacy & Security (Diagnostics) | NFR-SEC-02 | Remove frame and group; restore 3-step dots and Finish button | Onboarding cases | S1 |
| GAP-27 | APPLIED in chrome 2026-12-09 on Kay's request (sidebar aligned to Figma 17:12297): Main / Sidebar Open uses radius 10 (address bar, pinned tiles) and 10 px side padding; neither is in the radius scale (4/6/8/12/16/full) or the spacing scale (DS-04), and the Figma variable collection has no value 10 | Main / Sidebar Open (17:12247) | — | Chrome CSS now uses the explicit values `10px` for side padding and radius, marked `GAP-27` in `style.css`; no new tokens. Scale and DS-04/DS-12 are unchanged; add the values to the scale only if Kay wants them as tokens | DS-04, DS-12 | S3 |
| GAP-28 | PARTLY APPLIED 2026-12-09 on Kay's request: pinned tile fill is now `bg/surface` as in Figma. Address bar stroke stays `border/control` (#6C6C70) in chrome because Figma uses `border/subtle` (#242428), which conflicts with the closed accessibility decision GAP-12; Kay decides | Main / Sidebar Open (17:12247) | NFR-A11Y-01 | Default: keep `border/control` and change the Figma stroke (GAP-12). If Kay prefers Figma, switch the stroke and re-check TC-A11Y-CONTRAST-01 | DS-01, TC-A11Y-CONTRAST-01 | S2 |
| GAP-29 | APPLIED in chrome 2026-12-09 on Kay's request: address bar 38 px (36 px in the collapsed top bar), tab row 34 px, pinned tile 54 x 40, icon button radius 8 | Main / Sidebar Open (17:12247) | — | Chrome CSS uses the Figma sizes as explicit values marked `GAP-29`; PRD §8 does not list them yet | DS-12 | S3 |
| GAP-17 | CLOSED 2026-12-09: About shows Architecture: Rust, Wry, WebKit (WKWebView) | Settings / About | FR-SET-07 | Show WebKit / macOS version | TC-UI-SETTINGS-ABOUT-01 | S2 |
| GAP-18 | CLOSED 2026-12-09: search field and empty-state frame added | Archived tabs | FR-TAB-16 | Add search field | TC-UI-ARCHIVED-TABS-01 | S2 |
| GAP-19 | CLOSED 2026-12-09: Retry, Go back, Search instead; PRD section 13.1 | Error · Site can’t be reached | FR-ERR-02 | Align buttons, or decide 01 OD-15 | TC-UI-ERROR-PAGE-NOT-FOUND-01 | S2 |
| GAP-20 | CLOSED 2026-12-09: range selector added; saved passwords kept, off by default; PRD section 13.2 | Dialog / Clear browsing data | FR-HIS-03 | Add range selector, remove passwords | TC-UI-CLEAR-DATA-01 | S2 |
| GAP-21 | CLOSED 2026-12-09: default engine is Google | Settings / Search; Onboarding / 3 | FR-SET-04 | Decide 01 OD-14 | TC-UI-SETTINGS-SEARCH-01 | S3 |
| GAP-22 | CLOSED 2026-12-10: switch drawn off in Settings / About (17:12219, Toggle/off); the app default is already off (`updates.check_enabled = false`). Was: About showed automatic updates switched on; NFR-SEC-02 says the update check is opt-in | Settings / About | NFR-SEC-02 | Default the switch to off, or change the requirement | TC-UI-SETTINGS-ABOUT-02 | S2 |
| GAP-23 | CLOSED 2026-12-09: error pages redrawn without icon circles and boxed lists (PRD 13.3) | All six Error frames | FR-ERR-01..04, FR-SEC-05 | Shared text layout | TC-UI-ERROR-LAYOUT-01..03 | S2 |
| GAP-24 | CLOSED 2026-12-09: Chromium `ERR_*` names replaced by WebKit `NSURLErrorDomain` codes | Error frames | FR-ERR-01, -02; FR-SEC-05 | Show the code WebKit reports | TC-FR-SEC-05-05 | S2 |
| GAP-25 | CLOSED 2026-12-10: ghost Skip added before Get started in Onboarding / 1 Welcome (17:13206); the app still has no Skip on Welcome (T-105). Was: Welcome had no Skip control although onboarding must be skippable | Onboarding / 1 Welcome | FR-ONB-01 | Add a ghost Skip button | TC-UI-ONBOARDING-1-WELCOME-01 | S2 |
| GAP-26 | CLOSED 2026-12-10: LICENSE and PRIVACY.md exist; Onboarding / 4 Privacy and Settings / Privacy & Security link the policy. Was: Step 4 asks users to accept a license and privacy policy that do not exist | Onboarding / 4 Privacy | FR-ONB-01, NFR-OSS-01 | Write both, or remove the sentence (01 OD-11, OD-18) | TC-UI-CRASH-REPORTS-01 | S2 |

Severity scale used in this table: S1 blocks sign-off (accessibility or shortcut conflict), S2 must fix before release candidate, S3 fix before final polish.

---

## 8. UI defect severity and result log

### 8.1 Severity

| Severity | Definition | Examples | Sign-off impact |
|---|---|---|---|
| S1 Critical | Blocks use, causes data loss, fails WCAG A/AA on essential content, or keyboard cannot reach a control | Focus trapped in palette; Save button unreachable; text/tertiary on essential label | Blocks release |
| S2 Major | Visible design-system break, wrong state, wrong token, clipped content at a supported window size | Hard-coded hex; URL wraps in address bar; empty favicon square | Blocks RC |
| S3 Minor | Small pixel or spacing deviation within tolerance boundary, cosmetic copy | 2 px offset outside TOL-POS; inconsistent empty-state copy | Fix before final polish |
| S4 Trivial | Cosmetic, no user impact | Anti-alias difference inside TOL-COLOR | Backlog |

### 8.2 Result log template

Empty. Fill in during execution. One row per execution of a test case.

| Date | Build (commit / version) | Test ID | PRD FR ID | Figma frame | Result (Pass / Fail / Blocked / N/A) | Measured value (ratio, px, ms, fps) | Tolerance applied | Severity (if fail) | Defect ID | Screenshot / evidence path | Tester | Notes |
|---|---|---|---|---|---|---|---|---|---|---|---|---|
|  |  |  |  |  |  |  |  |  |  |  |  |  |

Defect ID format: `UI-<nnn>` (e.g. UI-001), tracked in the issue tracker and linked from 06-PROGRESS-TRACKER.md.

Usability session log (fill per participant, after sessions):

| Participant | Date | T1 success / time | T2 | T3 | T4 | T5 | SUS score | Notes |
|---|---|---|---|---|---|---|---|---|
| P1 (Kay, pilot) |  |  |  |  |  |  |  |  |
| P2 |  |  |  |  |  |  |  |  |
| P3 |  |  |  |  |  |  |  |  |
| P4 |  |  |  |  |  |  |  |  |
| P5 |  |  |  |  |  |  |  |  |

---

## Appendix A. FR coverage index

| FR ID | Covered by |
|---|---|
| FR-NAV-01..03 | §3.1 Main; TC-UX-TRUNC-02 |
| FR-NAV-04 | §4.1 TC-UX-KB-MAIN-01; TC-UI-OVERLAY-COMMAND-PALETTE-01 |
| FR-NAV-05 | TC-UI-OVERLAY-COMMAND-PALETTE-05 |
| FR-NAV-06 | TC-UI-MAIN-SIDEBAR-OPEN-08; TC-UI-SIDEBAR-TAB-CONTEXT-MENU-STATES-06 |
| FR-NAV-07 | TC-UI-ERROR-INSECURE-CONNECTION-03 |
| FR-NAV-08 | TC-UI-MAIN-SIDEBAR-OPEN-09 |
| FR-TAB-01 | TC-UI-MAIN-SIDEBAR-OPEN-12, -13; GAP-10 |
| FR-TAB-02 | TC-UI-MAIN-SIDEBAR-OPEN-04; TC-UI-SIDEBAR-TAB-CONTEXT-MENU-STATES-04 |
| FR-TAB-03 | TC-UI-MAIN-SIDEBAR-OPEN-05; TC-UI-SIDEBAR-TAB-CONTEXT-MENU-STATES-07 |
| FR-TAB-04 | TC-UI-MAIN-SIDEBAR-OPEN-06; TC-UI-SIDEBAR-TAB-CONTEXT-MENU-STATES-05 |
| FR-TAB-05 | TC-UI-SIDEBAR-TAB-CONTEXT-MENU-STATES-01..03 |
| FR-TAB-06 | TC-UI-MAIN-SIDEBAR-OPEN-10; TC-UX-DND-01..04 |
| FR-TAB-07 | TC-UI-SETTINGS-SHORTCUTS-02 |
| FR-TAB-08 | §3.1 Collapsed/Peek 01..04; §4.4 |
| FR-TAB-09 | TC-UI-MAIN-SIDEBAR-OPEN-07; TC-UI-SETTINGS-APPEARANCE-02 |
| FR-TAB-10 | TC-UI-SETTINGS-GENERAL-03; TC-UX-DND-01 |
| FR-TAB-11 | §3.7 TAB-OVERVIEW 01..03 |
| FR-TAB-12 | GAP-13 (no frame) |
| FR-CMD-01..04 | §3.2 COMMAND-PALETTE 01..07; TC-UX-SC-02 |
| FR-FIND-01..02 | §3.2 FIND-IN-PAGE 01..04 |
| FR-DL-01..04 | §3.4 DOWNLOADS 01..05; TC-UI-DOWNLOADS-* |
| FR-HIS-01..04 | §3.4 HISTORY 01..05; TC-UI-SETTINGS-PRIVACY-SECURITY-02 |
| FR-BKM-01..03 | §3.4 ADD-BOOKMARK, BOOKMARKS; TC-UI-ONBOARDING-2-IMPORT-01 |
| FR-SEC-01..02 | §3.4 SITE-INFO 01..04 |
| FR-SEC-03 | §3.4 PERMISSION-PROMPT 01..03 |
| FR-SEC-04 | TC-UI-SETTINGS-PRIVACY-SECURITY-01, -04 |
| FR-SEC-05 | TC-UI-ERROR-INSECURE-CONNECTION-01..02, TC-UI-ERROR-LAYOUT-03 |
| FR-SEC-06 | §3.8 PRIVATE-WINDOW 01..03 |
| FR-SEC-07 | TC-UI-SETTINGS-PRIVACY-SECURITY-03 |
| FR-MENU-01 | TC-UI-PAGE-ACTIONS-01, -03 |
| FR-MENU-02 | §3.4 SHARE-MENU 01..03 |
| FR-MENU-03 | §3.4 TOASTS 01..04 |
| FR-MENU-04 | TC-UI-PAGE-ACTIONS-02 |
| FR-MENU-05 | §1.4 (verified in functional plan); GAP-13 |
| FR-MENU-06 | TC-UI-NATIVE-WINDOW-01..02 |
| NFR-DIST-02 | TC-UI-LETHE-BRAND-01 |
| FR-SET-01 | §3.5 (all Settings cases) |
| FR-SET-02 | TC-UI-SETTINGS-GENERAL-01, -02 |
| FR-SET-03 | TC-UI-SETTINGS-APPEARANCE-01, -03, -04 |
| FR-SET-04 | TC-UI-SETTINGS-SEARCH-01..02; TC-UI-ONBOARDING-3-SEARCH-DEFAULT-01 |
| FR-SET-05 | TC-UI-SETTINGS-SIDEBAR-TABS-01..02 |
| FR-SET-06 | TC-UI-SETTINGS-SHORTCUTS-01, -03 |
| FR-SET-07 | TC-UI-SETTINGS-ABOUT-01..03 |
| FR-SET-08 | Functional plan (no UI frame) |
| FR-ONB-01 | §3.6 ONBOARDING 1..3 |
| FR-ADV-01 | §3.7 SPLIT-VIEW 01..04; TC-UX-DND-06 |
| FR-ADV-02 | §3.7 AI-ASSISTANT-PANEL 01..03 (N/A, DROPPED 2026-12-03) |
| FR-ADV-03 | §3.7 PICTURE-IN-PICTURE 01..03 |
| FR-ADV-04 | §3.7 NEW-TAB-PAGE 01..04; TC-UX-EMPTY-07 |
| FR-ERR-01 | TC-UI-ERROR-NO-INTERNET-01..02, TC-UI-ERROR-LAYOUT-01 |
| FR-ERR-02 | TC-UI-ERROR-PAGE-NOT-FOUND-01..02, TC-UI-ERROR-LAYOUT-02 |
| FR-ERR-03 | TC-UI-ERROR-TAB-CRASHED-01 |
| FR-TAB-13..17, FR-SET-09..12, FR-ONB-02, FR-ERR-04 | §3.10 (FR-TAB-13, -14 are covered by TC-UI-PERFORMANCE-01) |
| FR-SET-13 | TC-UI-SETTINGS-ABOUT-01 |
| FR-NAV-09, FR-SET-14, FR-SEC-08 | §3.10 |
| NFR-A11Y-01 | §5 |
| NFR-UX-01 | §2 (DS-01..DS-11) |
| NFR-PERF-02 | TC-UX-ANIM-04, -05 |
| NFR-SEC-02 | TC-UI-SETTINGS-ABOUT-02 |

Open questions for Kay (not decided in PRD):
1. Minimum window size: CLOSED 2026-12-11, 720x480.
2. Content card radius: RESOLVED 12 (GAP-09).
3. Sidebar toggle shortcut: CLOSED (Cmd+S, revised by Kay 2026-12-09; Save page = Cmd+Shift+S).
4. GAP-12 applied in Figma: `border/control` `#6C6C70` on form controls, `color/hc/*` variables for increased contrast (Starter plan allows one mode). Tertiary text `#96969F`.
