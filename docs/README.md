# Lethe Browser — Documentation Index

> **Naming:** the product is **Lethe**: `lethe-*` crates, `lethe://`, `Lethe.app` and `LETHE_*`. The profile lives in `Lethe/` (database `lethe.db`); support for profiles, schemes and variables of the former name was removed on 2026-12-09. The bundle identifier is `app.lethebrowser.Lethe`. The Figma variable collection keeps its original name.

| # | Document | Purpose | Status |
|---|---|---|---|
| 01 | [BRD](01-BRD.md) | Why: business objectives, scope, stakeholders, risks | Draft |
| 02 | [PRD](02-PRD.md) | What: functional/non-functional requirements with stable IDs (FR-*, NFR-*) | v1.0.0 |
| 03 | [Tech Architecture](03-TECH-ARCHITECTURE.md) | How: ADRs, components, data model, security, spikes | Draft |
| 04 | [Functional Test Plan](04-TEST-PLAN-FUNCTIONAL.md) | 299 test cases per FR/NFR, traceability matrix | Draft |
| 05 | [UI/UX Test Plan](05-TEST-PLAN-UIUX.md) | Visual, interaction, accessibility, design-system conformance | Draft |
| 06 | [Progress Tracker](06-PROGRESS-TRACKER.md) | Status of every requirement, milestone, blocker, defect | Live |
| 07 | [Task Plan](07-TASK-PLAN.md) | Order and breakdown of the remaining work, with dependencies | Proposed |
| 08 | [Adjustments](08-ADJUSTMENTS.md) | Working list of things to fix, enhance or check, and the owner's findings (Indonesian) | Live |

## Rules
- PRD is the source of truth for IDs. Other docs cite IDs, never redefine them.
- Change a requirement: edit 02-PRD.md first, then tracker (06), then test cases (04/05), then the task plan (07) if the work changes.
- Update 06 at the end of every work session.
- Run `python3 docs/tools/tracker_stats.py` after editing PRD or tracker. Exit code 1 means an ID is missing or unknown.

## Reading order
New to the project: 02 PRD, 06 Tracker, 07 Task Plan, 03 Architecture, then 01 BRD. Tester: 04 and 05.

## Design source
Figma file `o58WEkUowypEyP3zud1UU5`, page `lethe` (sections `UI · Core`, `UI · Panels`, `UI · Advanced`, `UI · Settings`, `UI · v1.0.0 Tambahan`; variable collection `Cora`). Local build scripts: `~/.hermes/cache/scratch/fig`.

## HTML view
`python3 docs/tools/build_html.py` renders all docs to `docs/html/` (dark theme). Open `docs/html/index.html`.
