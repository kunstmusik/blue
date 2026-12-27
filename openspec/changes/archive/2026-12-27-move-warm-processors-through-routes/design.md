## Context

Electron live-mixer-reconciliation.ts and live-routing-reconciliation.ts associate a retained effect with its startup owner. Csound per-instance state survives moving its execution to another tap. Native MixerRoutingPlan and MixerRevisionPublication already support interleaved effect tokens and Sends.

## Decisions

Start with one independently qualified private stereo delay and no competing startup effects. Preserve all established fixed profiles and ordinary project compilation. Check identity, definition, writer, bypass and tap constraints. Use a logical placement before slot resolution and a physical placement only for the delivered image. Never activate a different processor from an ordinal match. Compare audio under non-unity gains and verify the ringing tail, not just acknowledgements. Carry forward independent cold insertion and automation work.

## UI scope

No visible change. The desktop admission and history wiring follow separately.

## Constitution and license review

Original Rust and tests in the existing GPL-3.0-or-later scopes. Blue's Electron and native engine sources are behavioral references. No new runtime, build or packaging dependencies, assets, platform integration, native bindings, helper responsibilities, Node dependency or grant. Check engine behavior only with controlled silent fixtures. Retain existing supported platform paths and failure handling.
