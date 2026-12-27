## Context

Electron's `packages/blue-data/src/blue-data/live-orchestra-plan.ts` binds private revisions to a route. Blue Engine's stock Orchestra revisions have explicit Mixer and source-route declarations. Rust currently allows direct sources and a bounded writable builder.

## Decisions

Begin with one numeric scheduled GenericInstrument, stereo Mixer and its own strip feeding Master. Reject extra dependencies, alternate tap layouts and incompatible writer substitutions. Resolve the strip by identity. Keep the Mixer last for both assignment 1 and sparse assignments. Validate the stock declaration and event, then use Mixer address 80 after the original and replacement voices at addresses 64 through 79. Compare both paths against the ordinary scheduled output. Check metering on the actual writer as well as the requested startup. Preserve exact checks outside the authored body and existing live-owned values. Use the existing shared engine and test held and later notes separately. Keep new owners, withdrawal, Track allocation and combined structural edits separate.

## UI scope

No visible change. The existing Apply to Audio action and control gestures retain their appearance.

## Constitution and license review

Original Rust and tests in the existing GPL-3.0-or-later scopes. Blue's Electron and native engine sources are behavioral references. No new runtime, build or packaging dependencies, assets, platform integration, native bindings, helper responsibilities, Node dependency or grant. Check engine behavior only with controlled silent fixtures. Retain existing supported platform paths and failure handling.
