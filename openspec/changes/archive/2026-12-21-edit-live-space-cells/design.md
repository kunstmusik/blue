## Context

Independent local clipboards prevent moving a phrase between editors.

## Goals / Non-Goals

Support shared single-object clipboard actions and typed Live Space cell edits with fresh identities and reset trigger state. Check stale menus, drafts, replacement, undo, reload and object restrictions.

## Electron UI reference

Compare packages/blue-app/src/renderer/components/workbench/panels/VirtualKeyboardPanel.tsx, blue-live/LiveSpaceTab.tsx and clips/ClipDestinationDialog.tsx at feeac857d. Capture the same launcher project at 1200×768 and 100% zoom and 900×650 at 120% zoom on dark macOS at 2×. Check control order, status and menu placement, empty and unsupported states. Preserve keyboard release on blur and the existing native tab geometry. Record differences.

## Decisions

Keep existing playback qualification. Unimplemented editors or unsupported types must be identified. Never silently replace the original during copy.

## Risks / Trade-offs

Paste — When a compatible object is pasted into a live cell, the copy has independent identity and starts disabled.

Cut — When the user cuts an occupied cell, one Undo restores the source and its bindings.

## Constitution and license review

Original work in the existing GPL-3.0-or-later scope. No new runtime, build or packaging dependencies, helper operations, Node launches or assets. Existing notices apply.
