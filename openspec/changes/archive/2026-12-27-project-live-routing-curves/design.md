## Context

Electron at 3f9ae2263 associates live automation with the confirmed routing owner in packages/blue-app/src/main/live-routing-reconciliation.ts. The held playback case in packages/blue-app/src/main/live-routing-controls.integration.test.ts covers a new Send. Native Blue Engine exposes live-mixer-route-automation-v1. An assignment made in a running Score can address a control that did not exist in the generated orchestra.

## Decisions

Use existing typed automation parameters, the original pass origin and the current project revision. Match the owner, parameter, role and domain before producing a proposal. Never expose raw native channel names. The host must still prove current ownership at delivery. Do not loosen ordinary graph admission or reinterpret saved project data.

## UI scope

No visible change. Keep the existing Mixer controls, dimensions, fonts, focus and keyboard actions. This change governs what the running engine can play.

## Constitution and license review

Original Rust implementation and tests in the existing GPL-3.0-or-later scopes. Electron supplies behavior for comparison. No new runtime, build or packaging dependencies, third-party code, licenses, notices, assets, native APIs, platform services or permission changes. No Node requirement or extension of existing helper responsibilities. Preserve explicit history ownership, deterministic model projections, portable WASM and controlled silent engine checks.
