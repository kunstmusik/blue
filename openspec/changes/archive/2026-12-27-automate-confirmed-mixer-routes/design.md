## Context

Electron at 3f9ae2263 associates live automation with the confirmed routing owner in packages/blue-app/src/main/live-routing-reconciliation.ts. The held playback case in packages/blue-app/src/main/live-routing-controls.integration.test.ts covers a new Send. Native Blue Engine exposes live-mixer-route-automation-v1. An assignment made in a running Score can address a control that did not exist in the generated orchestra.

## Decisions

Require both `live-mixer-route-automation-v1` and `live-mixer-route-automation-handoff-v1` in addition to the control contract. Accept only continuous curves anchored at time zero with values in range. Use only a currently confirmed opaque endpoint. Check independent support for Send amount, Subchannel level and Balance. Keep shared, compiled and unconfirmed targets outside this path. Use existing runtime curve operations with the same validation and point limits. Preserve an installed owner on definite refusal. Track an incomplete release, suppress unsafe manual writes and retire on ambiguity. A curve cannot transfer to a recycled token. Ordinary gates and unrelated controls must remain available. Verify real held audio on the silent backend.

## UI scope

No visible change. Keep the existing Mixer controls, dimensions, fonts, focus and keyboard actions. This change governs what the running engine can play.

## Constitution and license review

Original Rust implementation and tests in the existing GPL-3.0-or-later scopes. Electron supplies behavior for comparison. No new runtime, build or packaging dependencies, third-party code, licenses, notices, assets, native APIs, platform services or permission changes. No Node requirement or extension of existing helper responsibilities. Preserve explicit history ownership, deterministic model projections, portable WASM and controlled silent engine checks.
