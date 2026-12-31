## Context

Historical Spec Kit 115 defines the ten pairs and frame rules. Existing transport and editors use the project time state. New-project settings already enumerate the ten choices.

## Goals / Non-Goals

Change display settings for an open project. Keep authored coordinates, selection, snap preference, playback and CSD intact. Exclude bulk conversion of object and marker time bases.

## Decisions

Validate a complete ruler draft or one rate and counting-mode pair through ScoreTimingEdit. Use the existing timing swap, without preparing geometry, and classify these changes as stored during playback. Both serialized rates derive from the same state. Keep explicit playhead modes in the owning Workbench, following Electron's local state. Only the shared format goes into history. Recheck document revision and owning frame before application. Closing the dialog discards unconfirmed values.

## Risks / Trade-offs

SMPTE labels identify containing frames on the physical clock. TIME fields store whole milliseconds. Electron MarkersPanel.tsx feeds parsed beats to packages/blue-app/src/shared/project-editor/patch-score.ts and packages/blue-data/src/time/time-utilities.ts rounds to nearest milliseconds. That maps 24 fps frame 02 to 83 ms, inside frame 01 after reload. For typed SMPTE only, follow the inspector and store the earliest whole millisecond inside the requested frame (84 ms here). Keep ordinary gestures, loaded values and display changes unchanged. Elapsed hours can exceed 23.

## Electron UI reference

At 9f10910f8 inspect packages/blue-app/src/renderer/components/workbench/panels/score/RulerConfigDialog.tsx and packages/blue-app/src/renderer/components/menu-bar/ToolbarDisplays.tsx. Preserve the dark ruler dialog, primary and optional secondary selectors, one SMPTE format selector, Cancel and OK, and checked Playhead submenus. Use Kit controls with existing typography and omit the separate batch conversion controls to leave authored time bases untouched.

Electron screenshots at 9f10910f8 on macOS at 2× display scale, dark theme with sine.blue, 1200×768 at 100% app zoom and 900×650 at 120%, timing-ref/wide-offline-EVzpC1 and small-offline-kSOgFJ. Ruler.png shows a centered 448-unit pane, Primary Ruler, two conversion sections, Secondary Ruler, SMPTE Settings and right-aligned Cancel and OK. SMPTE.png shows the checked 24 fps row in the ten-item dropdown. Playhead.png shows Primary and Secondary, then a checked Sync to Primary Ruler, example labels and a nested SMPTE menu. Use existing Kit chevrons and checkmarks.

## Constitution and license review

Rechecked Principles I–VI. Original GPL-3.0-or-later model and desktop changes, preserving existing MIT attribution. Reuse the existing SMPTE implementation and its public calculation references. No new dependencies, native services, assets or packaging changes.
