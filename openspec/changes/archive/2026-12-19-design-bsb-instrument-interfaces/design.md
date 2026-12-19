# Phase 49 design

## Context

The portable design operations need a desktop editor with the same local coordinates and measured control boxes as performance mode.

## Electron UI reference

The dark Electron reference at `2a350097c` uses `packages/blue-app/src/renderer/components/workbench/panels/orchestra/bsb/BSBInterfaceEditor.tsx`, `BSBInterfaceCanvas.tsx`, `BSBGridSettingsPanel.tsx`, `BSBPropertySheet.tsx`, `widgets/WidgetWrapper.tsx` and the workbench theme. Before implementation, captured the running macOS Electron app on Control study, Orchestra 1 Signal, bottom and right docks collapsed at 1200×768 and 900×650 with 2× backing and 100% and 120% zoom. The canvas begins at x312 y207 in the larger window. Match its #26334c fill, Edit Mode checkbox in the preset row, 2px selection ring and 5px resize handles, 29px breadcrumb, minimum 600×400 scrollable content, 12px splitter and 250px Properties and Grid sheet. Check the selected Oscillator and the nested Gain knob. Multi-selection commands and font and preset dialogs follow separately.

## Decisions

Keep mode, group path, selection and drag state in BsbSurface. Share layout and painting with performance mode and calculate changes from the authored dimensions, including extra readings, labels and group insets in the visual box. Rebuild projections on revision changes, cancel obsolete drafts and recheck frame ownership on deferred commands. Use the existing inline field settlement and history paths. Preserve unexposed collection properties.

## Risks and recovery

Verify stale targets, invalid values, no-ops and branching after undo. Reject a conflicting operation before any part becomes visible. Restore all affected fields on undo and invalidate playback on publication and replay. Retain the existing XML contract.

## Constitution and license review

Checked the ownership, portability, lifecycle and licensing rules before research and again after design. Original GPL-3.0-or-later code, informed by the existing Electron application and MIT Blue data behavior. No external source, new dependency or asset. Existing notices and distribution obligations remain in place.
