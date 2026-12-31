## Context

Phase 259a combines the Live Space inspection lifecycle with the established Pattern row editor. A saved cell ID might equal an unrelated opaque Score key. Treat the owner as part of every target.

## Electron UI reference

At a75090f08, packages/blue-app/src/renderer/components/workbench/panels/blue-live/LiveSpaceTab.tsx selects a cell for editing on click and toggles enablement on double-click. Compare packages/blue-app/src/renderer/components/workbench/panels/ScoreObjectEditorPanel.tsx. Baseline captures at dd026d865. Before integration I compared the dark Electron Live Space using blue-live-pattern.blue at 1200 × 768 and 100% and 900 × 650 and 120% on macOS at 2×. Click the enabled Pulse at the first row and column. Live Space and Live Code sit above Tempo, Repeat every, Repeat and both trigger actions. The inactive audio status wraps to a second line in the small view. Saved Sets is to the left of the amber row. The lower Score Object Editor shows Beats 4, Sub 4, 16 steps, a Click row with two lit steps, Pattern Score and its note text. The short view leaves less space for the grid. Retain the distinction between performance selection and opening a draft in GPUI. Placement Test requires a Score owner.

Keep GPUI single-click performance selection and Enter, Space or Edit Pattern for explicit editor focus as for Live Piano Roll. Keep shared Body controls, dense grid labels, enabled state styling and the disabled placement-only Test button. Trigger Selected remains the Live preparation route.

## Goals / Non-Goals

Use existing dimensions, row and paint controls on direct cells. Do not unwrap linked objects or add another trigger, editor or session.

## Decisions

1. Resolve document and revision before slot, ID and direct content. Reuse the same detached projection and compact inverse as the Score grid. A Live-specific row transition follows row reorder through replay without touching an unrelated selection.
2. Live Space owns trigger selection and the workbench owns editor switches. Settle drafts before leaving. Capture the owner on the binding, reject stale requests and refresh shifted cells only by surviving ID. Clear missing targets. Check frame and binding before transferring focus.
3. Use the existing Live phrase reconciliation policy. Invalidate pending preparations on revision change, retain healthy passes and previously accepted input, and read committed rows for the next preparation.

4. Match LiveSpaceTab.tsx at line 452 by settling a focused Live Pattern input before explicit triggering. Revalidate the frame, selected target, binding and input run across deferred publication. Reject incomplete input visibly. Repeat retains its existing revision boundary. Committing an edit cancels Repeat and requires explicit restart.
5. Preserve the editor view by document and surviving Live ID across band edits. Keep exact slot checks for commands and revision checks for gestures.

## Risks / Trade-offs

Row indices are meaningful only at a particular revision. Discard outdated gestures and use explicit transitions for row changes. Roll back the additive route and wrapper together if required. Existing saves remain readable.

## Constitution and license review

Reviewed before and after design. Original Rust and harness changes within GPL-3.0-or-later. Test data combines existing Blue-authored blue-live-piano-roll and exchange-study fixtures. No third-party code or assets added. No new runtime, build or packaging dependencies, Node integration or native services. Keep independent builds and the established portable, host and UI boundaries.

## Deferred trigger ownership

The pending row trigger counts as a wanted preparation. Its callback holds the request token. Stop, replacement or a newer request invalidates the token. Before submitting, check it again along with the current project, row, frame and input. Preserve the reason when another audio transition is in progress.
