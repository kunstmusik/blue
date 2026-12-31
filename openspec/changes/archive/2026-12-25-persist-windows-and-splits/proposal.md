## Why

The desktop workbench currently persists dock layouts, floating dock frame bounds, and `score_header_width` (`score.main`), leaving major parts of Electron's window and split-location persistence incomplete:

- Top-level `main` and `settings` windows open at hardcoded centered sizes and do not persist bounds or display state across restarts; `main` also lacks a `window_min_size` floor.
- Floating Effect Interface and Track Instrument windows do not retain session-only bounds per target.
- The other 9 Electron-registered split panes are unpersisted: 5 exist as view-local splitters (`orchestra.outer`, `udo.workspace.outer`, `bsb.interface.properties`, `piano-roll.field-editor`, `soundfont-viewer.tables`, with keyboard/a11y gaps on the last 3) and 4 remain static non-resizable layouts (`pattern-object.layers`, `pattern-object.score`, `line-object.lines`, `zak-line-object.lines`).
- `ResetLayout` (`Window → Reset Windows`) resets only the active workbench window's dock profile rather than clearing and resetting all open windows, session editor bounds, and split locations.

## What Changes

- Add an app-wide versioned layout store (`window-layout.json`, `version: 1`) alongside `workbench-{project,preview,source}.json` using atomic writes, bounded reads, a coalesced background writer, quit flush, and revision tracking.
- Persist top-level `main` and `settings` window normal bounds and display state (`normal`, `maximized`, `fullscreen`) using shared multi-display and macOS inset recovery, and add a `window_min_size` floor for main windows.
- Retain session-only per-target bounds for floating Effect Interface and Track Instrument windows, restored on reopen within the session and cleared on project close/replace, target removal, or `ResetLayout`.
- Persist all 10 Electron `SplitId` locations in `window-layout.json` with one-time fallback from `workbench-project.json`'s `score_header_width`, separate horizontal and vertical extents for responsive splits (`orchestra.outer`, `soundfont-viewer.tables`), and display-only clamping so narrowing a window never overwrites saved sizes.
- Add interactive splitters (pointer drag, cancel on Escape/blur/deactivation/mouse exit, keyboard resize, `Role::Splitter`, `aria_label`, `aria_value`) for `PatternEditor` (`pattern-object.layers`, `pattern-object.score`), `LineObject` (`line-object.lines`), and `ZakLineObject` (`zak-line-object.lines`), and add keyboard/accessibility parity to `piano-roll-field-splitter`, `bsb-sheet-divider`, and `soundfont-viewer.tables`.
- Extend `ResetLayout` (`Window → Reset Windows`) to clear `window-layout.json`, clear the active workbench profile, clear session editor bounds, and reset all open windows and live splitters to defaults without dirtying project history or discarding unsaved edits.

## Capabilities

### New Capabilities

- None.

### Modified Capabilities

- `desktop-workbench`: Persist top-level window bounds/display state, keep session-only editor window bounds, make all 10 internal split panes interactive, accessible, and persisted, and extend `Reset Windows` across open windows and splits.

## Impact

- `apps/blue-gpui/src/main.rs`, `apps/blue-gpui/src/settings.rs`
- `apps/blue-gpui/src/workbench.rs`, `apps/blue-gpui/src/workbench/preferences.rs`, `apps/blue-gpui/src/workbench/preferences/storage.rs` (or a new sibling `apps/blue-gpui/src/window_layout/` module)
- `apps/blue-gpui/src/workbench/frames/bounds.rs` (promoted shared display recovery helpers)
- `apps/blue-gpui/src/workbench/effects.rs`, `apps/blue-gpui/src/workbench/effects/frame.rs`, `apps/blue-gpui/src/workbench/track_instrument.rs`
- `apps/blue-gpui/src/workbench/timeline/split.rs`, `apps/blue-gpui/src/workbench/score_panel.rs`
- `apps/blue-gpui/src/workbench/orchestra/split.rs`, `apps/blue-gpui/src/workbench/opcodes/split.rs`
- `apps/blue-gpui/src/workbench/bsb/designer.rs`, `apps/blue-gpui/src/workbench/bsb/designer/canvas.rs`
- `apps/blue-gpui/src/workbench/piano_roll/field_lane.rs`, `apps/blue-gpui/src/workbench/piano_roll/field_lane/view.rs`
- `apps/blue-gpui/src/workbench/soundfont_viewer/view.rs`
- `apps/blue-gpui/src/workbench/pattern_editor.rs`, `apps/blue-gpui/src/workbench/sound_object_editor/lines/view.rs`
- No new crate/package, `.blue` XML schema change, or C++ change.
