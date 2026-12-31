## Context and decisions

Phase 202a was scoped against 19808f0b5. At 19808f0b5 timeline/structure/headers.rs opens GenericScore and navigates PolyObject, but reports a refusal for PatternObject. A composer must be able to edit the inner rhythm independently of which outer steps trigger it.

In rust/crates/blue-data/src/project/score/{pattern_grid,nodes}.rs resolve the row and its direct source together. Add a source-specific checked address for grid inspection and editing, without widening placed_object_path or the placement target list. Keep existing placed-only errors and wire forms intact. At apps/blue-gpui/src/project/inspection.rs and workbench/timeline/structure/headers.rs hand off after draft settlement. Never synthesize a placement for a trigger. PatternLayerHeader.tsx routes both Properties and Edit Sound Object to selectSource. Reuse that selection path for both actions without granting general properties access.

## Failure and recovery

Keep rendering free of durable writes. The owning GPUI entity validates current targets before publishing any project change through typed history. Discard stale callbacks, keep unapplied input recoverable and leave redo intact on rejection. If a comparison already passes, retain the behavior and add only the missing evidence or regression coverage.

## Electron UI reference

Inspect packages/blue-app/src/renderer/components/workbench/panels/score/PatternLayerHeader.tsx at 19808f0b5. Capture the running Electron baseline before implementation. Two equal-name Pattern rows with different PatternObject sources and sparse outer triggers. Capture Edit Sound Object, Properties and the inner grid. Use matched dark windows at 1200 × 768 and 100% zoom, then 900 × 650 and 120%. Start on macOS at 2× and record actual scale on each host. Compare focus, disabled states, typography, spacing, clipping and hit regions against DESIGN.md and docs/typography.md. Record source-backed differences when a reference state is unavailable.

On macOS the running Electron reference at a7f637f7c showed two Pulse rows on the same axis with distinct inner patterns Signal 1 and Signal 2. In both dark windows specified above the context menu started with Edit Sound Object, then insertion, removal and push controls and Properties. Editing the second row revealed Signal 2, and Properties on the first restored Signal 1. The bottom editor showed Beats 4, Sub 4, 16 steps, Test, row name and gates, grid, then Pattern Score. Reuse the GPUI Pattern editor's sizing and focus. Keep Test visibly disabled for an embedded source until audition can address it independently.

## Constitution and license review

Use original Blue GPL-3.0-or-later work under LICENSING.md. Electron and live TypeScript serve as behavioral references. Preserve existing MIT and Apache-2.0 notices. No transferred source, assets, new native bindings, runtime, build or packaging dependencies, Node launches or indirect helper expansion. Existing verification tooling stays separate. No inventory or bundle changes are expected.
