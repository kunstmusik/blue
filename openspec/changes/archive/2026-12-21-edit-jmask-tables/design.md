## Context

A JMask table belongs to one selected parameter and one field. Graph edits change the authored points and use existing typed JMask draft submission.

## Electron UI reference

Compare `packages/blue-app/src/renderer/components/workbench/panels/score-object/editors/jmask/TableEditor.tsx` and `JMaskEditor.tsx` at `e8bda8262`. Use a Segment table with an interior point in a fresh dark macOS project. The table plot is 100 CSS pixels high. Electron keeps endpoint times while adjusting endpoint values. Pressing an empty part of the graph inserts a point, right-click removes an interior point, and dragging updates the preview before publishing. Matched screenshots use 1200 × 768 at 100% and 900 × 650 at 120%, both at display scale 2. Record graph and dock differences in desktop evidence.

## Decisions

Bind pointer state to the table, owning frame, placement, revision and graph geometry. Keep preview points local to the gesture, preserve authored order for duplicate times and publish the completed gesture as one history operation through the existing JMask editing path. Numeric fields continue to use Apply. Cancel on stale scope or gesture cancellation. Save, Apply, Undo and Redo cancel an outstanding pointer preview before settling other edits. Verify draw order independently of ordering a Heap. The reference can supply a controlled shuffle sequence without changing the production runtime.

## Constitution and license review

Original desktop code and tests under the existing Rust scope. The captured project and fixtures are Blue-authored. The TypeScript reference retains its existing license. No dependencies, distributed assets, subprocesses or helper responsibilities change.
