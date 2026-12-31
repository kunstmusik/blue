## Context

Electron live-mixer-reconciliation.ts tracks processor identity separately from location. MixerRoutingPlan and LiveMixerHost already support typed processing entries mixed with Sends. Phase 271a admitted a retained delay. A new processor has to be prepared on the current pass.

## Decisions

Keep a Send-only projection for independent gate updates. Materialize the wire rows once using explicit processor owner keys, after actual token allocation. Keep the same rows through publication and readback. Reject a missing owner, capacity failure or mixed incompatible update before partial adoption. Start with known stereo lanes and independent delay code with no parameter writers. Keep initial processor, cold and disabled entries distinct. Reuse the same placement path for copies when qualified. Verify the existing native budget and compare both channels on a controlled held signal. Keep UDOs and automated writers separate.

## UI scope

No visible change. This change prepares and proves the optional host path without changing controls or desktop admission.

## Constitution and license review

Original Rust and tests in the existing GPL-3.0-or-later scopes. Blue's Electron and native engine sources are behavioral references. No new runtime, build or packaging dependencies, assets, platform integration, native bindings, helper responsibilities, Node dependency or grant. Check engine behavior only with controlled silent fixtures. Retain existing supported platform paths and failure handling.
