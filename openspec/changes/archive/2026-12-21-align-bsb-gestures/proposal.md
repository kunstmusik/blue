## Why

A detached preview can exceed the original design canvas. A two-axis controller also needs keyboard access to both values.

## What Changes

- Allow a live design preview to extend the canvas without losing its drag or changing the document early.
- Compare XY keyboard focus and command behavior with Electron, preserving range, locks and cancellation.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `desktop-workbench` — BSB designer and performance gestures.

## Impact

Retain owner, frame, scale and revision guards. Treat growth from a local preview separately from changes to the coordinate system.
