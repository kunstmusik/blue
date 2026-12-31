## Context

Electron's packages/blue-app/src/main/live-routing-workflow.integration.test.ts and renderer/components/workbench/panels/mixer controls use an existing pass for structural route edits. The Rust host supports receipt-based routes in Phase 268. The current GPUI queue still assumes fixed owners and compares levels as compiled channels.

## Decisions

1. Keep initial activation narrow. Prefer the companion on supported ordinary Score playback starting without returns and Sends. Preserve existing startup Send previews and control delivery with fixed routing until Phase 270. Keep the normal fallback when negotiation is unavailable. Do not divert shared or scheduled playback.
2. Qualify the typed command and its inverse. Preserve unrelated structural notices. Keep control owners at startup on their compiled channels, post new return levels and Send values via the topology and distinguish changes by document identity. Never use an authored ordinal as a live address.
3. Reconcile on the acknowledged pass only. Fence rejected control openings, stale work, unavailable bindings and superseded or cancelled runs. Respect ordered control barriers and preserve authored changes on failure.
4. Exercise the command stream and a deterministic held stereo capture separately. Distinguish real engine evidence from simulations and untested physical output.

## UI scope

No visible change. The existing Mixer panel, shortcuts, operations and feedback are reused. This change determines which running pass can apply those commands.

## Constitution and license review

Original Rust and tests in the existing GPL-3.0-or-later scopes. Blue's Electron and native engine sources are behavioral references. No new runtime, build or packaging dependencies, assets, platform integration, native bindings, helper responsibilities, Node dependency or grant. Check engine behavior only with controlled silent fixtures. Retain existing supported platform paths and failure handling.
