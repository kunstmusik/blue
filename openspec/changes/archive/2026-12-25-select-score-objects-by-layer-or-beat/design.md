## Context and decisions

Phase 200. Selecting a section across many layers by dragging can include objects crossing the intended boundary.

Add a pure query next to workbench/timeline/structure.rs. Use committed timeline entries in group, row and item order, including offscreen rows of the active view. Preserve the typed editor target of each entry including interleaved Track clips. Interleave Track clips by KeyedTimelineClip.slot in blue-data project/score/timeline.rs, the index among both clips and placements. Fill other slots with placements in authored order. Never sort equal starts by type. Include unresolved entries for Select Layer and skip a boundary comparison when its required bounds are unavailable. Pattern row sources and painted occurrences are outside this query. A nested projection never falls back to the root. Capture the unsnapped menu beat using the shared scroll and axis transform, together with frame, project, revision, navigation path, row and geometry. Avoid recomputing from the later pointer or a placement snap.

Publish a single replacement selection through the existing editor handoff. Leave row focus, MIDI ownership and the clipboard independent. Keep unsupported multi-edits gated. Cancel on dismissal, changed geometry, stale identity or rejected draft settlement. These commands never commit an object edit. Test the clean case separately from an independently settled pending draft.

## Electron UI reference

Inspect packages/blue-app/src/renderer/components/workbench/panels/ScorePanel.tsx at 324a652b6. Relative references below use the panels directory or the named package source root.

ScorePanel.tsx and score/layer-groups/{ScoreTimeCanvas,ScoreTimeCanvasContextMenus,TrackLayerGroupCanvas}.tsx plus score-timeline-gesture-utils.ts in that directory. Compare renderer/tests/score-time-canvas-cross-group.test.tsx and track-layer-group-canvas.test.tsx. Order Select Layer, Select All Before, Select All After in the empty-area menu.

The [Score panel audit](../../specs/desktop-workbench/panel-review.md) at ecbd0b403 records aligned beat starts, header column and row spacing, with transport wrapping in the constrained view. That resting view cannot verify this interaction. Before implementation capture the running dark Electron Score on macOS at 1200 × 768, 100% and 900 × 650, 120%, scale 2. Start with a disposable rust/fixtures/sine.blue copy, add the rows in task 1.1 and record exact state and revision. Match GPUI with the same inputs. Use Body 13/16 regular, 28–32 unit menu rows, semantic menu and focus colors, keyboard traversal and explicit disabled states. Retain Blue’s compact toolbar. Record deviations and distinguish headless checks from native input on macOS, Linux and Windows.

## Constitution and license review

Original GPL-3.0-or-later Rust and GPUI work under LICENSING.md. Electron provides behavioral and visual references only. Retain existing MIT notices. No incorporated source, assets, runtime, build or packaging dependencies, Node services, native bindings or permission changes. Keep .blue canonical, portable calculations host-neutral and execution opt-in. Selection remains transient and must never enter ProjectHistory. Recheck these boundaries after implementation.
