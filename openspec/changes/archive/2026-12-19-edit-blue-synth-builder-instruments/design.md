# Phase 46 design

## Context

BlueSynthBuilder assignments need a playable instrument surface and editable code. A stored width or height can describe one part of a widget. Using it as the entire control would clip captions, values and nested groups.

## Electron UI reference

Captured the running Electron app in dark mode at `8ef407767` (last Electron revision `de8c8f666`) on macOS at 1200 × 768 and 900 × 650, 2× scale, 100% and 120% zoom, using `hidden_laws.blue`, `patternsLayerGroupExample.blue`, `blueLiveMidi.blue` and `bsb-controls.blue`. Follow `packages/blue-app/src/renderer/components/workbench/panels/orchestra/BlueSynthBuilderEditor.tsx`, its `bsb` children and `widgets/utils.ts`. The 300 px arrangement and divider precede Instrument Editor and Comments, a 35 px Interface / Code / UDO strip, preset bar and dark `#26334c` surface. Code tabs sit below the editor. The hidden laws Cut dial stores 60 px but renders at 60 × 92, while the Space group grows from 20 × 20 to 253 × 162.

## Decisions

Keep authored widget sizes and positions separate from derived layout. Share logical pixel measurements, drawing and hit testing for a future effect owner. Scale once with the window rem. Use measured text with bundled font fallbacks. Inspect representative Java Swing views at `3ca3f4057` for historical intent. Use measured Electron performance geometry by default, documenting differences and guarding against double counting. Open on the performance surface irrespective of saved designer mode. Leave designer functions, UDO authoring, live channel writes and other control gestures for separate changes.

Instrument drafts stay in the existing project editor and use the existing save, switch and conflict guards. Only a builder has an always-on text field. A pointer gesture previews on the surface, then emits at most one typed change for the bound assignment and revision. Loss of target, activation or an explicit cancel must discard the preview. The existing player regenerates on explicit replay.

## Risks and recovery

Test stale bindings, invalid helper names, adjacent groups, zoom, missing fonts and constrained panes. Preserve the prior document, focus and history when an edit is refused. Compare actual wave amplitude with the same score before and after one gain edit.

## Constitution and license review

Reviewed ownership, parity and lifecycle rules before research and after design. Original GPL-3.0-or-later work. Electron and MIT Blue data inform behavior. Existing bundled notices and license texts cover the unchanged dependencies. No imported assets or new dependencies.
