# Phase 48 design

## Context

The performance surface can change a value but cannot create a new control, change its stored geometry or adjust the grid. The desktop and WASM clients need one reversible design contract.

## UI scope

No visible change. This change establishes the portable document operations before the desktop editor uses them.

## Decisions

Use the controls and property definitions in `packages/blue-app/src/renderer/components/workbench/panels/orchestra/bsb/BSBInterfaceCanvas.tsx`, `BSBPropertySheet.tsx` and `packages/blue-app/src/shared/project-editor/bsb-widgets.ts` at `2a350097c`. Extend BsbEdit inside the document’s existing ArrangementEdit. Stage mutations on the detached builder before publication. Accept explicit widget IDs, named fields, signed legacy positions on load and nonnegative authored placement. Use the existing Java-compatible writer and preserve stored group minima. Guard unsafe structural changes instead of silently rewriting instrument code or deleting linked data. Keep Edit Mode, selection and previews local to GPUI.

## Risks and recovery

Verify stale targets, invalid values, no-ops and branching after undo. Reject a conflicting operation before any part becomes visible. Restore all affected fields on undo and invalidate playback on publication and replay. Retain the existing XML contract.

## Constitution and license review

Checked the ownership, portability, lifecycle and licensing rules before research and again after design. Original GPL-3.0-or-later code, informed by the existing Electron application and MIT Blue data behavior. No external source, new dependency or asset. Existing notices and distribution obligations remain in place.
