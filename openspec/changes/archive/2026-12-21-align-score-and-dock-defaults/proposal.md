## Why

In Phase 156, matched Electron and GPUI captures of `rust/fixtures/scheduled-piano-roll.blue` noted differences in layer header depth, collapsed panel labels, and bottom-rail defaults. Phase 162 aligns fresh Score and dock defaults with Electron, verifies saved layout migration independently from visual changes, and captures matched screenshots at normal and constrained window sizes and multiple zoom levels.

## What Changes

- Align fresh editable-project collapsed bottom-rail defaults to offer `[Mixer, Output]` when no `GenericScore` phrase is selected (even when `mixer.enabled` is false), matching Electron's `openAtStartup: true` descriptors without squeezing auto-opened `GenericScore` sessions at high zoom.
- Render Electron's `auxiliaryRailLabel` text on bottom rail buttons and slideout headers while preserving full tooltips, accessibility labels, and `blue-rail-{title}` debug selectors.
- Suppress the redundant `"Sound layers · Score"` group banner for a single root PolyObject named `"Score"` when it has no note processors attached, placing `Piano` directly below `Manage` / Beat Ruler like Electron.
- Add independent saved layout migration tests covering legacy v1 layouts without `MixerTopComponent`, v1 layouts with `[Mixer, Output]`, retired panels (`ProjectDetails`, `Syntax`), duplicate/invalid/future envelopes, and `ResetLayout` restoring fresh defaults without losing unsaved edits.
- Add ordinary GPUI geometry, zoom, menu-reachability, and keyboard-navigation tests on `rust/fixtures/scheduled-piano-roll.blue` at `1200×768 / 100%`, `900×650 / 120%`, and `1200×768 / 150%` (display scale 2), and compare real headless Metal-rendered GPUI captures against baseline Electron captures.

## Capabilities

### Modified Capabilities

- `desktop-workbench`: Align fresh Score header depth, bottom-rail startup panels (`[Mixer, Output]`), bottom-rail/slideout labels, and saved layout migration guarantees with Electron.

## Impact

- Desktop only (`apps/blue-gpui/src/workbench/`): `registry.rs`, `presentation.rs`, `rail.rs`, `workbench.rs`, `timeline.rs`, `timeline/note_processors.rs`, `preferences/tests.rs`, and `transport_test.rs`.
- No changes to `blue-data`, `.blue` XML, CSD generation, dependencies, Node.js boundary, or `openspec/changes/add-app-zoom/`.
