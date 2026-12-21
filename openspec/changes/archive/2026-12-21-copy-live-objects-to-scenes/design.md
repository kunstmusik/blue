## Context

A live phrase needs an explicit destination in the scene launcher.

## Goals / Non-Goals

Allow a supported Blue Live object to be copied to a chosen Track and scene with the Clips destination dialog. Test copy independence, changed destinations, cancellation, occupied cells and project undo.

## Electron UI reference

Compare packages/blue-app/src/renderer/components/workbench/panels/VirtualKeyboardPanel.tsx, blue-live/LiveSpaceTab.tsx and clips/ClipDestinationDialog.tsx at feeac857d. Capture the same launcher project at 1200×768 and 100% zoom and 900×650 at 120% zoom on dark macOS at 2×. Check control order, status and menu placement, empty and unsupported states. Preserve keyboard release on blur and the existing native tab geometry. Record differences.

## Decisions

Reuse the transfer owner, revision and occupancy checks. This action does not infer scene structure from Live Space.

## Risks / Trade-offs

Scene transfer — When the user confirms a valid target, an independent clip is added and the Live Space object stays intact.

Stale selection — When the project or slot has changed, the transfer cannot overwrite the new contents.

## Constitution and license review

Original work in the existing GPL-3.0-or-later scope. No new runtime, build or packaging dependencies, helper operations, Node launches or assets. Existing notices apply.
