# Phase 51 design

## Context

The performance bar can recall a preset. Authors also need to capture their own settings, organize folders and keep existing values in sync as the interface evolves.

## Electron UI reference

The preimplementation Electron reference at `2a350097c` is `packages/blue-app/src/renderer/components/workbench/panels/orchestra/bsb/BSBPresetBar.tsx`, `PresetsManagerDialog.tsx` and the shared project editor. Captured the running app with Control study, Orchestra 1 Signal, bottom and right docks collapsed, macOS dark, 2× backing. At 1200×768 and 900×650 use the same preset menu, Dynamics submenu, Update control and centered tree dialog. Compare 100% and constrained 120% with the selected Soft preset and check nested names, current marker, context actions, sizing and keyboard dismissal.

## Decisions

Keep preset data in the canonical builder. Reference a folder by its path of indices in the captured revision. Reference a preset by its unique ID. Separate tree presentation and prompt state from the document. Use the shared strict reader and writer for portable preset transfers, rekey copied entries and reject malformed or unsafe data. Validate the captured assignment, revision and frame at submission. Preserve the established recall path and control binding rules.

## Risks and recovery

Verify stale targets, invalid values, no-ops and branching after undo. Reject a conflicting operation before any part becomes visible. Restore all affected fields on undo and invalidate playback on publication and replay. Retain the existing XML contract.

## Constitution and license review

Checked the ownership, portability, lifecycle and licensing rules before research and again after design. Original GPL-3.0-or-later code, informed by the existing Electron application and MIT Blue data behavior. No external source, new dependency or asset. Existing notices and distribution obligations remain in place.
