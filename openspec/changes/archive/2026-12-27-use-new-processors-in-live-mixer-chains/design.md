## Context

Electron live-routing-reconciliation.ts includes each processor at its desired placement. The host now joins processing and placement independently of display names.

## Decisions

Use the new path on supported initial layouts only. Include placement and processor identity in equality and refusal handling. Preserve history labels, stale replies and compiled fallback. Measure actual sound separately from simulated commands.

## UI scope

No visible change. Existing Mixer gestures, labels and feedback remain the interface.

## Constitution and license review

Original Rust and tests in the existing GPL-3.0-or-later scopes. Blue's Electron and native engine sources are behavioral references. No new runtime, build or packaging dependencies, assets, platform integration, native bindings, helper responsibilities, Node dependency or grant. Check engine behavior only with controlled silent fixtures. Retain existing supported platform paths and failure handling.
