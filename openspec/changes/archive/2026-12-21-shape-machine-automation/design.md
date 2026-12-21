## Context

Numeric text alone does not offer the direct envelope manipulation in Electron.

## Goals / Non-Goals

Support placement-local point gestures and retain the correct phase and parameter throughout each gesture. Verify cancellation, stale selection, curve constraints, playback output and a single undo per commit.

## Electron UI reference

At 4f3e0ebe9 compare packages/blue-app/src/renderer/components/workbench/panels/score-object/editors/MachineEditor.tsx and MachineAutomationControls.tsx, BSBInterfaceEditor and BSBUDOPanel. Match the Electron macOS 2× screenshots at 1200×768 and 100% zoom and 900×650 and 120% zoom. Keep the dark tab strip, Interface, Instrument, Score, Automation, UDO and Comments hierarchy with Test on the right. Reuse the GPUI BSB layout and account for the properties dock.

## Decisions

Preserve existing contracts outside this scope. Keep host I/O and lifecycle in the host and preserve cancellation and failure diagnostics.

The compiler keeps private parameter bounds and decimal resolution with the playback binding, outside XML and the JS payload. The prepared engine pass checks collisions and reuses automation projection. Live reseeding leaves these private controls alone. Exercise the normal Player with disposable null audio and verify the performed levels on replay.

## Risks / Trade-offs

Gesture end — When a value or point drag finishes, the result is one undoable edit to the intended parameter.

Cancel — When the gesture is cancelled or loses its target, the original values are retained.

## Constitution and license review

Original work in the existing GPL-3.0-or-later scope. No new runtime, build or packaging dependencies, helper operations, Node launches or assets. Existing notices apply.
