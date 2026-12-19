# Phase 47 design

## Context

Existing instruments combine dials with sliders, selectors, files, text and envelopes. The performer needs the same stable targets, physical control bounds and single undo steps across those controls.

## Electron UI reference

Captured the running Electron app in dark mode at `8ef407767` (last Electron revision `de8c8f666`) on macOS at 1200 × 768 and 900 × 650, 2× scale, 100% and 120% zoom, using `hidden_laws.blue`, `patternsLayerGroupExample.blue`, `blueLiveMidi.blue` and `bsb-controls.blue`. Follow `packages/blue-app/src/renderer/components/workbench/panels/orchestra/BlueSynthBuilderEditor.tsx`, its `bsb` children and `widgets/utils.ts`. The 300 px arrangement and divider precede Instrument Editor and Comments, a 35 px Interface / Code / UDO strip, preset bar and dark `#26334c` surface. Code tabs sit below the editor. The hidden laws Cut dial stores 60 px but renders at 60 × 92, while the Space group grows from 20 × 20 to 253 × 162. Captures from the control study include the XY readout, both slider banks, line, selector, text and file fields. Follow `packages/blue-app/src/renderer/components/workbench/panels/orchestra/bsb/widgets/BSBXYControllerWidget.tsx` and sibling controls. Retain the documented single-readout XY correction.

## Decisions

Use Electron’s nearest step relative to the minimum for pointer, keyboard and typed slider input. Apply the portable model’s exact decimal resolution to that candidate for both preview and publication. This adds a pure Rust method on the detached resolution without changing its serialized form. Keep typed numeric entry strict and finite.

Measure each child recursively with its own title, caption, readout and any button. Size each BSBGroup body independently on both axes from the largest of the authored minimum, 20 px and the farthest local child edge plus 10 px. A visible title may set the width minimum and adds its height above the body. The 1 px border affects the child origin. Signed local positions never rebase siblings. Do not persist measured sizes. Use the same paint clip to constrain bank hits and numeric inputs.

Use the performance surface as the owner of temporary pointer state, menus and fields. Resolve hits from the same unscaled layout as drawing. Apply a single existing BsbEdit on release or accepted entry. Keep the selection of a line disposable. Guard pending text and delayed file selection by revision, stable assignment, control and frame. Machine-local file selection belongs in GPUI. Continue to render changes on explicit replay.

Workbench arbitrates competing inputs across frames. Keep rejected text for correction, preserve pending edits across deactivation, and require a choice when both a score field and an instrument field are pending. Revoking a chooser’s authority on hide leaves the picker lock in place until its own reply. Converting a POSIX filename containing a literal backslash to a Csound path would select another file, so the picker diagnoses this case.

## Risks and recovery

Exercise lost focus, stale targets, cancelled previews, removal constraints, zoom, presets and automated members. A failed change must leave no partial document writes. Keep designer commands, preset management, live streaming and UDO authoring separate.

## Constitution and license review

Reviewed ownership, parity and lifecycle rules before research and after design. Original GPL-3.0-or-later work. Electron and MIT Blue data inform behavior. Existing bundled notices and license texts cover the unchanged dependencies. No imported assets or new dependencies.
