## Context and decisions

Phase 204a was scoped against 19808f0b5. Phase 163 delivered table editing but left the crosshair, marker emphasis and coordinate readout open. A composer needs to see the exact point being adjusted.

Inspect TableEditor.tsx and JMaskEditor.tsx. In apps/blue-gpui/src/workbench/sound_object_editor/sequencers/jmask/graph.rs reuse Plot::position, value and hit, including zoom and clipping. Show the constrained preview while dragging. Clear hover on leave, table change or frame replacement. Preserve point ordering, endpoint locks and existing numeric drafts.

## Failure and recovery

Keep rendering free of durable writes. The owning GPUI entity validates current targets before publishing any project change through typed history. Discard stale callbacks, keep unapplied input recoverable and leave redo intact on rejection. If a comparison already passes, retain the behavior and add only the missing evidence or regression coverage.

## Electron UI reference

Inspect packages/blue-app/src/renderer/components/workbench/panels/score-object/editors/jmask/TableEditor.tsx at 19808f0b5. Capture the running Electron baseline before implementation. Reuse Phase 163’s Segment table with endpoint values 1 and 3 and an interior point at 0.4. Capture idle, hover, drag and a constrained scrolled editor. Use matched dark windows at 1200 × 768 and 100% zoom, then 900 × 650 and 120%. Start on macOS at 2× and record actual scale on each host. Compare focus, disabled states, typography, spacing, clipping and hit regions against DESIGN.md and docs/typography.md. Record source-backed differences when a reference state is unavailable.

## Constitution and license review

Use original Blue GPL-3.0-or-later work under LICENSING.md. Electron and live TypeScript serve as behavioral references. Preserve existing MIT and Apache-2.0 notices. No transferred source, assets, new native bindings, runtime, build or packaging dependencies, Node launches or indirect helper expansion. Existing verification tooling stays separate. No inventory or bundle changes are expected.
