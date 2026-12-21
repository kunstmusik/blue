## Context

The instrument a performer selects should be the one that sounds in focus mode.

## Goals / Non-Goals

Route Virtual Keyboard and managed hardware through an explicit direct or focused destination, declining unavailable targets. Test key release, project and target changes, focus loss, stale callbacks and held-note panic.

## Electron UI reference

Compare packages/blue-app/src/renderer/components/workbench/panels/VirtualKeyboardPanel.tsx, blue-live/LiveSpaceTab.tsx and clips/ClipDestinationDialog.tsx at feeac857d. Capture the same launcher project at 1200×768 and 100% zoom and 900×650 at 120% zoom on dark macOS at 2×. Check control order, status and menu placement, empty and unsupported states. Preserve keyboard release on blur and the existing native tab geometry. Record differences.

## Decisions

Use runtime identities and the managed Project Audio input contract. Do not expand the installed graph or infer assignment from a display name. Physical checks remain separate from simulated event delivery.

## Risks / Trade-offs

Focused assignment — When the selected instrument is admitted in the current run, play and release use the resolved target and original press.

No eligible target — When the selected target is unavailable, focus mode reports the limitation without sounding another instrument.

## Constitution and license review

Original work in the existing GPL-3.0-or-later scope. No new runtime, build or packaging dependencies, helper operations, Node launches or assets. Existing notices apply.
