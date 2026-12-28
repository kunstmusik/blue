## Context

Electron's packages/blue-data/src/automation/parameter.ts resolves an exact point to its authored value. Between STEP points it holds the previous value. Its separate decimal quantizer affects interpolation. The native evaluator already supports Step. Rust currently restricts the inserted writer to Linear.

## Decisions

Use the existing pass clock and curve projection, preserving the actual curve kind. Keep the continuous control policy, unit bounds and inactive numeric resolution. Compare the new writer to a fresh projection. The same initial definition, point-only and released amount receipts must reject shape changes and any different owner. Reuse the current private ports and ten millisecond manual ramp. Verify exact plateau boundaries on the engine clock. Positive resolution and exponential interpolation need independent evidence.

## Risks and verification

Exercise nonzero starts, projected points, held plateaus, edits, Undo and restoration. Verify a matching commit and stale preview cannot override a restored line. Distinguish an imported or pasted effect from a curve selector. Compare host samples with an independent expectation rather than a second serialization of the same plan. Roll back by declining live insertion while preserving the document.

## UI scope

No visible change. No new curve selector or gesture.

## Constitution and license review

Original Rust, existing controlled fixtures and protocols. No third-party assets, permission, dependency, Node runtime or platform service change.
