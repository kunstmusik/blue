# Phase 50 design

## Context

An instrument designer needs to work with related controls as a unit, reuse them without identity collisions and change their typography.

## Electron UI reference

Captured the running Electron build at `2a350097c`, dark macOS theme and 2× backing, using Control study, Orchestra 1 Signal with bottom and right docks collapsed. See `packages/blue-app/src/renderer/components/workbench/panels/orchestra/bsb/BSBInterfaceCanvas.tsx`, WidgetWrapper, FontChooserDialog and shared project-editor/bsb-widgets. At 1200×768 and 900×650 the Oscillator group contains four selectable children. The reference at 100% shows a blue translucent marquee, selection rings, contextual submenus, a nested group with Root and Oscillator breadcrumbs, and a 420px font dialog. Check 120% alongside the 100% capture. The Gain knob occupies 60×92 for its stored width 60. Use measured boxes to align and distribute, retain the authored family when the font is missing and apply a change only on OK.

## Decisions

Use immutable detached clipboard data local to the application, with fresh identities for pasted descendants. Use the existing projected layout for hit testing and measurement. A drag or marquee owns transient state and cancellation. Validate the active frame, group and assignment on deferred actions. Commit a confirmed font change via the typed property path. Preserve existing orphaned links and reject unsafe destructive operations.

## Risks and recovery

Verify stale targets, invalid values, no-ops and branching after undo. Reject a conflicting operation before any part becomes visible. Restore all affected fields on undo and invalidate playback on publication and replay. Retain the existing XML contract.

## Constitution and license review

Checked the ownership, portability, lifecycle and licensing rules before research and again after design. Original GPL-3.0-or-later code, informed by the existing Electron application and MIT Blue data behavior. No external source, new dependency or asset. Existing notices and distribution obligations remain in place.
