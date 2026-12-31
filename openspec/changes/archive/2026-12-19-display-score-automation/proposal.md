# Phase 68 — Score automation display modes

## Why

Composers need to see assigned automation in its timing context before they can edit points or regions. Phase 68 adds Score presentation on top of the Phase 66 projection and Phase 67 header.

## What Changes

- Add Score, Single Line, and Multi Line modes to the Score toolbar. Draw the appropriate lines and handles for each mode over the existing timeline.
- Keep curves aligned to rulers, bars, row resize, scrolling and zoom. Show a point's beat and value in Single Line mode.
- Keep mode and hover local to the view. Point and range editing arrive in Phases 69 and 70.

## Capabilities

### Modified Capabilities

- `desktop-workbench` — Show assigned Score automation and the mode-specific readout.

## Impact

GPUI Timeline consumes the committed catalog and row views. XML, edit commands, and engine control are outside this slice. The plan calls for original GPUI presentation using Electron as the behavioral and visual reference. No new dependencies or distributed assets are planned.
