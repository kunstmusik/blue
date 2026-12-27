## Context

Changes to the embedded BlueX7 program could leave an adaptation or dispatch substitution incomplete without failing the current digest comparison. Follow the Phase 217 audit and the current Rust ownership requirements.

## Goals / Non-Goals

Check the existing BlueX7 transformation. Keep the embedded asset, attribution, digest and live TypeScript comparison unchanged.

## Decisions

Use the crate-local asset and actual generated instrument. Verify marker counts and order, both selected and fallback algorithms and replacement of all required voice reads.

## Risks / Trade-offs

The transformation depends on the exact version of the asset. Exercise generated behavior in addition to checking input literals. Keep original resources and notices intact.

## UI scope

No visible change. The work strengthens an existing model invariant.

## Constitution and license review

Original Rust work in the existing GPL-3.0-or-later scope. Electron supplies a behavior reference. Preserve typed history and the engine boundary. No change to XML, dependencies, notices, bundled assets, platform APIs or Node use. No new permissions or device access.
