## Context

The version-one live route for a new Subchannel has one Balance coordinate. Electron at 3f9ae2263 checks the active panner in packages/blue-app/src/main/live-routing-reconciliation.ts. The Rust projection also checks dormant width and Dual Pan values. Switching back to Balance after editing another mode can therefore leave later supported Mixer changes unheard.

## Decisions

Use the active mode to choose the audible parameter set. Preserve the original binding checks on compiled strips. Continue to reject unknown targets, stale graph revisions and unsupported automation. Keep the last confirmed sound on refusal. Use ordinary typed edits, Undo and Redo for the project and keep the engine's acknowledgement separate from the history revision. Compare left and right channels on a paced null backend. No change to the native routing protocol or Mixer execution order.

## UI scope

No visible change. Keep the existing Mixer controls, dimensions, fonts, focus and keyboard actions. This change governs what the running engine can play.

## Constitution and license review

Original Rust implementation and tests in the existing GPL-3.0-or-later scopes. Electron supplies behavior for comparison. No new runtime, build or packaging dependencies, third-party code, licenses, notices, assets, native APIs, platform services or permission changes. No Node requirement or extension of existing helper responsibilities. Preserve explicit history ownership, deterministic model projections, portable WASM and controlled silent engine checks.
