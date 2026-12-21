## Context

A detached preview can exceed the original design canvas. A two-axis controller also needs keyboard access to both values.

## Goals / Non-Goals

Allow a live design preview to extend the canvas without losing its drag or changing the document early. Compare XY keyboard focus and command behavior with Electron, preserving range, locks and cancellation.

## Electron UI reference

Compare packages/blue-app/src/renderer/components/workbench/panels/orchestra/bsb/BSBInterfaceCanvas.tsx, BSBInterfaceEditor.tsx and widgets/BSBGroupWidget.tsx at 25c15b2c6. The nested Oscillator control study has a small configured group around a knob, slider, label and checkbox. Compare macOS dark screenshots at 1200×768 at 100% zoom and 900×650 at 120% zoom on a 2× display. Capture any differences in text, overflow, hit boundaries and selection.

## Decisions

Retain owner, frame, scale and revision guards. Treat growth from a local preview separately from changes to the coordinate system.

## Risks / Trade-offs

Expand preview — When a designer drags beyond the committed edge, the preview is visible and a release publishes one edit while Escape restores the original extent.

Stale gesture — When the owner or projection changes during a gesture, a late reply cannot publish against the new state.

Focused axis — When a keyboard gesture targets one axis, its supported keys affect only the intended value.

## Constitution and license review

Original work in the existing GPL-3.0-or-later scope. No new runtime, build or packaging dependencies, helper operations, Node launches or assets. Existing notices apply.
