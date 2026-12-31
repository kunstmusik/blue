## Context and decisions

Phase 203a was scoped against 19808f0b5. Phase 141 established child-derived bounds and macOS font advances. The remaining risk is a visible bank member resolving to a neighbor after native font substitution, zoom or recall.

Compare BSBGroupWidget.tsx, BSBHSliderBankWidget.tsx and BSBVSliderBankWidget.tsx. In apps/blue-gpui/src/workbench/bsb/{layout,paint,gesture,presets}.rs share resolved child geometry through clipping and scroll offsets. Keep authored coordinates independent of app zoom. Retain the measured minimum and ten-unit child padding from Phase 141. Do not add a font backend.

## Failure and recovery

Keep rendering free of durable writes. The owning GPUI entity validates current targets before publishing any project change through typed history. Discard stale callbacks, keep unapplied input recoverable and leave redo intact on rejection. If a comparison already passes, retain the behavior and add only the missing evidence or regression coverage.

## Electron UI reference

Inspect packages/blue-app/src/renderer/components/workbench/panels/orchestra/bsb/BSBInterfaceCanvas.tsx at 19808f0b5. Capture the running Electron baseline before implementation. Extend a disposable rust/fixtures/bsb-controls.blue copy with nested horizontal and vertical banks, a long italic caption and two presets. Record actual font resolution and the outermost sliders at both zoom levels. Use matched dark windows at 1200 × 768 and 100% zoom, then 900 × 650 and 120%. Start on macOS at 2× and record actual scale on each host. Compare focus, disabled states, typography, spacing, clipping and hit regions against DESIGN.md and docs/typography.md. Record source-backed differences when a reference state is unavailable.

## Constitution and license review

Use original Blue GPL-3.0-or-later work under LICENSING.md. Electron and live TypeScript serve as behavioral references. Preserve existing MIT and Apache-2.0 notices. No transferred source, assets, new native bindings, runtime, build or packaging dependencies, Node launches or indirect helper expansion. Existing verification tooling stays separate. No inventory or bundle changes are expected.
