## Context

At fc6eb8384 on macOS arm64, the 1200×801 dark sine project at 2× had all 26 panels open. Raising app zoom from 120% to 300% left Output visible above the active Clojure REPL. Choosing Clojure REPL again did not reveal its label.

## Goals / Non-Goals

Make app zoom and panel commands reveal the current label. Preserve independent browsing, focus, drag and selection. No new UI controls, shortcuts or project state.

## Electron UI reference

At fc6eb8384 see packages/blue-app/src/renderer/components/workbench/auxiliary-layout-dockview.ts and packages/blue-app/src/renderer/components/workbench/AuxiliaryTab.tsx. The prior matched comparison in openspec/specs/desktop-workbench/evidence.md under “Overflowing dock tabs” covers the sine project at 100% and 120%. Retain the existing Callout labels, close icons, directional fades and chevrons, and trailing actions. This corrects the offset of Blue’s GPUI overflow strip. It does not port Dockview geometry. No matched Electron 300% capture is claimed.

## Decisions

The strip compares its current selection, app scale and explicit activation request to its last layout. Use the measured tab bounds after layout. Keep explicit requests local to the pane already chosen by the workbench, including floating windows. Do not force selection into view on every paint.

## Risks / Trade-offs

An oversized label may only fit partially. Keep the existing leading-edge policy. Reuse the current modal and frame guards before focus and avoid delayed callbacks into old windows.

## Constitution and license review

Original work within the desktop GPL-3.0-or-later scope. No new runtime, build or packaging dependencies, Node helpers, copied assets, platform bindings, inventory or notice changes. This affects view state only and leaves history and project data intact.
