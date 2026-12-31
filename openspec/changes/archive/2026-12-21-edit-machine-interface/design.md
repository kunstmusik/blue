## Context

Machine currently exposes numeric parameter fields in place of the nested instrument surface.

## Goals / Non-Goals

Render the placement-owned BSB interface using the shared layout and route eligible edits and preset recall through typed history. Verify independent identities, group bounds, automated controls, drafts, undo, redo and reopen.

## Electron UI reference

At 4f3e0ebe9 compare packages/blue-app/src/renderer/components/workbench/panels/score-object/editors/MachineEditor.tsx and MachineAutomationControls.tsx, BSBInterfaceEditor and BSBUDOPanel. Match the Electron macOS 2× screenshots at 1200×768 and 100% zoom and 900×650 and 120% zoom. Keep the dark tab strip, Interface, Instrument, Score, Automation, UDO and Comments hierarchy with Test on the right. Reuse the GPUI BSB layout and account for the properties dock.

## Decisions

Preserve existing contracts outside this scope. Keep host I/O and lifecycle in the host and preserve cancellation and failure diagnostics.

## Risks / Trade-offs

Same private IDs — When two placements use the same widget and parameter IDs, an edit updates only the selected placement.

Preset recall — When a valid preset is recalled and undone, the widget bindings and generated output follow history.

Cancellation — When a gesture is interrupted by selection or a stale frame, no update reaches another placement.

## Constitution and license review

Original work in the existing GPL-3.0-or-later scope. No new runtime, build or packaging dependencies, helper operations, Node launches or assets. Existing notices apply.
